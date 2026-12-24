// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Values that are known while compiling.
//!
//! This follows the original down to the rounding of each step, also where the console would give
//! another number. The original rounds products before it adds to them, even for `fma`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::{Add, Mul};

use uam_types::{BaseType, Type};

use crate::{Constant, Inst, Ir, List, Op, Rvalue, SigId, VarId, VarMode};

/// The variables of a function whose value is known while its body is evaluated.
type Variables = HashMap<VarId, Constant>;

impl Rvalue {
    /// The value if it does not depend on anything that is only known when the shader runs.
    #[doc(alias = "constant_expression_value")]
    pub fn evaluate(&self, ir: &Ir) -> Option<Constant> {
        // Passes ask for each operation, and most are not known. This needs far less of the stack
        // in deep trees.
        if !self.is_known(ir) {
            return None;
        }
        self.evaluate_in(ir, None).map(Cow::into_owned)
    }

    /// Whether everything that the value is made of has a value.
    fn is_known(&self, ir: &Ir) -> bool {
        match self {
            Self::Error | Self::Texture(_) => false,
            Self::Constant(_) => true,
            Self::Var(d) => ir[d.var].constant_value.is_some(),
            Self::Index(i) => i.index.is_known(ir) && i.array.is_known(ir),
            Self::Field(f) => f.record.is_known(ir),
            Self::Swizzle(s) => s.value.is_known(ir),
            // The deep operand of a chain is mostly the first one.
            Self::Expr(e) => e.operands.iter().rev().all(|o| o.is_known(ir)),
        }
    }

    fn evaluate_in<'a>(
        &'a self,
        ir: &'a Ir,
        variables: Option<&'a Variables>,
    ) -> Option<Cow<'a, Constant>> {
        match self {
            Self::Error | Self::Texture(_) => None,
            Self::Constant(c) => Some(Cow::Borrowed(c)),
            Self::Var(d) => {
                if let Some(value) = variables.and_then(|v| v.get(&d.var)) {
                    return Some(Cow::Borrowed(value));
                }
                let var = &ir[d.var];
                if var.data.mode == VarMode::Uniform {
                    return None;
                }
                var.constant_value.as_ref().map(Cow::Borrowed)
            }
            Self::Index(i) => {
                let index = i.index.evaluate_in(ir, variables)?.u32(0);
                let array = i.array.evaluate_in(ir, variables)?;
                if array.ty.is_array() {
                    return match array {
                        Cow::Borrowed(array) => array.array_element(index).map(Cow::Borrowed),
                        Cow::Owned(array) => array.array_element(index).cloned().map(Cow::Owned),
                    };
                }
                // The original leaves out 64-bit integers here.
                if array.ty.is_integer_64() {
                    return Some(Cow::Owned(Constant::zero(array.ty.base_type())));
                }
                let (ty, rows) = if array.ty.is_matrix() {
                    (array.ty.column_type(), array.ty.vector_elements as usize)
                } else if array.ty.is_vector() {
                    (array.ty.base_type(), 1)
                } else {
                    return None;
                };
                let mut values = [0; 16];
                let first = index.wrapping_mul(rows as u32) as usize;
                for (to, from) in values[..rows]
                    .iter_mut()
                    .zip(array.values.iter().skip(first))
                {
                    *to = *from;
                }
                Some(Cow::Owned(Constant::new(ty, values)))
            }
            // The original does not look at the variables of the function here.
            Self::Field(f) => match f.record.evaluate_in(ir, None)? {
                Cow::Borrowed(record) => record.elements.get(f.field).map(Cow::Borrowed),
                Cow::Owned(record) => record.elements.get(f.field).cloned().map(Cow::Owned),
            },
            Self::Swizzle(s) => {
                let value = s.value.evaluate_in(ir, variables)?;
                let mut values = [0; 16];
                for (to, &from) in values.iter_mut().zip(s.mask.used()) {
                    *to = value.values[usize::from(from)];
                }
                Some(Cow::Owned(Constant::new(s.ty, values)))
            }
            Self::Expr(e) => {
                if e.ty.is_error() {
                    return None;
                }
                let operands = e.operands.iter().map(|o| o.evaluate_in(ir, variables));
                let operands: Vec<_> = operands.collect::<Option<_>>()?;
                calculate(e.op, e.ty, &operands).map(Cow::Owned)
            }
        }
    }
}

impl Ir {
    /// The result of calling a built-in function if all arguments are known.
    #[doc(alias = "constant_expression_value")]
    pub fn evaluate_call(&self, sig: SigId, args: &[Rvalue]) -> Option<Constant> {
        self.call(sig, args, None)
    }

    fn call(&self, sig: SigId, args: &[Rvalue], variables: Option<&Variables>) -> Option<Constant> {
        let callee = &self[sig];
        if callee.return_type == Type::VOID || !callee.is_builtin {
            return None;
        }
        let origin = &self[callee.origin.unwrap_or(sig)];
        let mut own = Variables::new();
        for (&parameter, arg) in origin.parameters.iter().zip(args) {
            let value = arg.evaluate_in(self, variables)?;
            own.insert(parameter, value.into_owned());
        }
        self.run(origin.body, &mut own)?
    }

    /// Runs instructions until one of them returns a value. The outer `None` means that the result
    /// is not known.
    #[doc(alias = "constant_expression_evaluate_expression_list")]
    fn run(&self, body: List, variables: &mut Variables) -> Option<Option<Constant>> {
        for node in self.iter(body) {
            match &self[node] {
                &Inst::Variable(var) => {
                    variables.insert(var, Constant::zero(self[var].ty));
                }
                Inst::Assign(assign) => {
                    if let Some(condition) = &assign.condition
                        && !condition.evaluate_in(self, Some(variables))?.to_bool(0)
                    {
                        continue;
                    }
                    let value = assign.rhs.evaluate_in(self, Some(variables))?.into_owned();
                    let (store, offset) = self.stored(&assign.lhs, variables)?;
                    store.copy_masked_offset(&value, offset, assign.write_mask);
                }
                Inst::Return(value) => {
                    let value = value.as_ref()?.evaluate_in(self, Some(variables))?;
                    return Some(Some(value.into_owned()));
                }
                Inst::Call(call) => {
                    let value = self.call(call.callee, &call.args, Some(variables))?;
                    let (store, offset) = self.stored(call.return_deref.as_ref()?, variables)?;
                    store.copy_offset(&value, offset);
                }
                &Inst::If(ref condition, then, otherwise) => {
                    let condition = condition.evaluate_in(self, Some(variables))?;
                    if !condition.ty.is_boolean() {
                        return None;
                    }
                    let branch = if condition.to_bool(0) {
                        then
                    } else {
                        otherwise
                    };
                    if let Some(result) = self.run(branch, variables)? {
                        return Some(Some(result));
                    }
                }
                _ => return None,
            }
        }
        Some(None)
    }

    /// The constant that something to write to is a part of, and the first component of the part.
    #[doc(alias = "constant_referenced")]
    fn stored<'a>(
        &self,
        place: &Rvalue,
        variables: &'a mut Variables,
    ) -> Option<(&'a mut Constant, usize)> {
        match place {
            Rvalue::Var(d) => Some((variables.get_mut(&d.var)?, 0)),
            Rvalue::Field(f) => {
                let (record, _) = self.stored(&f.record, variables)?;
                Some((record.elements.get_mut(f.field)?, 0))
            }
            Rvalue::Index(i) => {
                let index = i.index.evaluate_in(self, Some(variables))?;
                if !index.ty.is_scalar() || !index.ty.is_integer() {
                    return None;
                }
                let index = index.i32(0);
                let (store, offset) = self.stored(&i.array, variables)?;
                let ty = i.array.ty();
                if ty.is_array() {
                    let last = store.elements.len().checked_sub(1)?;
                    let element = &mut store.elements[index.clamp(0, last as i32) as usize];
                    return Some((element, 0));
                }
                let index = usize::try_from(index).ok()?;
                if ty.is_matrix() {
                    let rows = ty.vector_elements as usize;
                    (index < ty.matrix_columns as usize).then_some((store, index * rows))
                } else {
                    (index < ty.vector_elements as usize).then_some((store, offset + index))
                }
            }
            _ => None,
        }
    }
}

/// The bits of a number the way [`Constant`] keeps them.
trait Bits {
    fn bits(self) -> u64;
}

macro_rules! bits {
    ($($ty:ty: |$value:ident| $bits:expr),*) => {
        $(impl Bits for $ty {
            fn bits(self) -> u64 {
                let $value = self;
                $bits
            }
        })*
    };
}

bits! {
    f32: |v| v.to_bits().into(),
    f64: |v| v.to_bits(),
    i32: |v| (v as u32).into(),
    u32: |v| v.into(),
    i64: |v| v as u64,
    u64: |v| v,
    bool: |v| v.into()
}

/// Rust leaves open which NaN an operation gives, and it depends on the processor. These give the
/// first operand that is NaN, signaling ones before others, like the original, or a positive one
/// if there is none.
trait Real: Copy + Add<Output = Self> + Mul<Output = Self> {
    fn or_nan(self, x: Self, y: Self) -> Self;

    fn plus(self, y: Self) -> Self {
        (self + y).or_nan(self, y)
    }

    fn times(self, y: Self) -> Self {
        (self * y).or_nan(self, y)
    }
}

macro_rules! real {
    ($($ty:ident: $quiet:expr),*) => {
        $(impl Real for $ty {
            fn or_nan(self, x: Self, y: Self) -> Self {
                if !self.is_nan() {
                    return self;
                }
                let nans = || [x, y].into_iter().filter(|v| v.is_nan());
                let nan = nans()
                    .find(|v| v.to_bits() & $quiet == 0)
                    .or_else(|| nans().next())
                    .unwrap_or(Self::NAN);
                Self::from_bits(nan.to_bits() | $quiet)
            }
        })*
    };
}

real!(f32: 1 << 22, f64: 1 << 51);

/// `None` for operations whose result the original does not calculate.
fn calculate(op: Op, ty: Type, args: &[Cow<Constant>]) -> Option<Constant> {
    let a = &*args[0];
    let base = a.ty.base;
    let mut values = [0; 16];
    match op {
        Op::AllEqual => values[0] = a.has_value(&args[1]).bits(),
        Op::AnyNequal => values[0] = (!a.has_value(&args[1])).bits(),
        _ if a.ty.is_array() => return None,
        Op::Mul
            if (a.ty != args[1].ty || a.ty.is_matrix())
                && !a.ty.is_scalar()
                && !args[1].ty.is_scalar() =>
        {
            multiply_matrix(a, &args[1], &mut values);
        }
        Op::Dot => {
            let b = &args[1];
            let components = 0..a.ty.components() as usize;
            values[0] = if base == BaseType::Double {
                components
                    .fold(0f64, |sum, i| sum.plus(a.f64(i).times(b.f64(i))))
                    .bits()
            } else {
                components
                    .fold(0f32, |sum, i| sum.plus(a.f32(i).times(b.f32(i))))
                    .bits()
            };
        }
        Op::PackSnorm2x16 | Op::PackUnorm2x16 | Op::PackHalf2x16 => {
            values[0] = pack(op, a, 2);
        }
        Op::PackSnorm4x8 | Op::PackUnorm4x8 => values[0] = pack(op, a, 4),
        Op::UnpackSnorm2x16 | Op::UnpackUnorm2x16 | Op::UnpackHalf2x16 => {
            unpack(op, a.u32(0), &mut values[..2]);
        }
        Op::UnpackSnorm4x8 | Op::UnpackUnorm4x8 => unpack(op, a.u32(0), &mut values[..4]),
        Op::PackDouble2x32
        | Op::PackSampler2x32
        | Op::PackImage2x32
        | Op::PackInt2x32
        | Op::PackUint2x32 => values[0] = double_word(a, 0),
        Op::UnpackDouble2x32
        | Op::UnpackSampler2x32
        | Op::UnpackImage2x32
        | Op::UnpackInt2x32
        | Op::UnpackUint2x32 => {
            values[0] = a.word(0).into();
            values[1] = a.word(1).into();
        }
        Op::VectorExtract => {
            let last = i32::from(a.ty.vector_elements) - 1;
            values[0] = a.values[args[1].i32(0).min(last).max(0) as usize];
        }
        Op::VectorInsert => {
            values = a.values;
            if let Some(value) = values.get_mut(args[2].u32(0) as usize) {
                *value = args[1].values[0];
            }
        }
        Op::Vector => {
            for (value, arg) in values.iter_mut().zip(args) {
                *value = arg.values[0];
            }
        }
        Op::Csel => {
            each(&mut values, a.ty, |i| {
                args[if a.bool(i) { 1 } else { 2 }].values[i]
            });
        }
        Op::Lrp => {
            each(&mut values, a.ty, |i| {
                let amount = if args[2].ty.is_scalar() { 0 } else { i };
                if base == BaseType::Double {
                    let (x, y, a) = (a.f64(i), args[1].f64(i), args[2].f64(amount));
                    x.times((1.0 - a).or_nan(a, a)).plus(y.times(a)).bits()
                } else {
                    let (x, y, a) = (a.f32(i), args[1].f32(i), args[2].f32(amount));
                    x.times((1.0 - a).or_nan(a, a)).plus(y.times(a)).bits()
                }
            });
        }
        Op::Fma => {
            each(&mut values, a.ty, |i| {
                if base == BaseType::Double {
                    a.f64(i).times(args[1].f64(i)).plus(args[2].f64(i)).bits()
                } else {
                    a.f32(i).times(args[1].f32(i)).plus(args[2].f32(i)).bits()
                }
            });
        }
        Op::BitfieldExtract => {
            each(&mut values, a.ty, |i| {
                extract_bits(base, a.u32(i), args[1].i32(i), args[2].i32(i)).bits()
            });
        }
        Op::BitfieldInsert => {
            each(&mut values, a.ty, |i| {
                insert_bits(a.u32(i), args[1].u32(i), args[2].i32(i), args[3].i32(i)).bits()
            });
        }
        _ if op.operands() == 1 => {
            let components = a.ty.components() as usize;
            for (value, &x) in values.iter_mut().zip(&a.values[..components]) {
                *value = unary(op, base, x)?;
            }
        }
        _ => {
            let b = &*args[1];
            let one_each = matches!(
                op,
                Op::Less
                    | Op::Gequal
                    | Op::Equal
                    | Op::Nequal
                    | Op::LogicAnd
                    | Op::LogicXor
                    | Op::LogicOr
                    | Op::Pow
                    | Op::Ldexp
            );
            let shift = matches!(op, Op::Lshift | Op::Rshift);
            let components = if one_each || b.ty.is_scalar() {
                a.ty.components()
            } else {
                b.ty.components()
            };
            for (i, value) in values[..components as usize].iter_mut().enumerate() {
                let at = |c: &Constant| {
                    if !one_each && c.ty.is_scalar() { 0 } else { i }
                };
                // The original reads the amount of a shift with the size of the other operand.
                let right = match (shift, a.ty.is_64bit()) {
                    (false, _) => b.values[at(b)],
                    (true, false) => b.word(at(b)).into(),
                    (true, true) => double_word(b, at(b)),
                };
                *value = binary(op, base, a.values[at(a)], right)?;
            }
        }
    }
    Some(Constant::new(ty, values))
}

/// Calculates as many components as a value of type `ty` has.
fn each(values: &mut [u64; 16], ty: Type, component: impl Fn(usize) -> u64) {
    for (i, value) in values[..ty.components() as usize].iter_mut().enumerate() {
        *value = component(i);
    }
}

/// The 64 bits at a position if the components stood behind each other in memory.
fn double_word(value: &Constant, index: usize) -> u64 {
    if value.ty.is_64bit() {
        value.values[index]
    } else {
        u64::from(value.word(2 * index)) | u64::from(value.word(2 * index + 1)) << 32
    }
}

fn unary(op: Op, base: BaseType, value: u64) -> Option<u64> {
    use BaseType::{Bool, Double, Float, Int, Int64, Uint, Uint64};
    let (f, d) = (f32::from_bits(value as u32), f64::from_bits(value));
    let (i, u) = (value as i32, value as u32);
    let (i64, u64) = (value as i64, value);
    Some(match (op, base) {
        (Op::BitNot, Int | Uint) => (!u).bits(),
        (Op::BitNot, Int64 | Uint64) => !u64,
        (Op::LogicNot, Bool) => (value == 0).bits(),
        (Op::Neg, Int | Uint) => u.wrapping_neg().bits(),
        (Op::Neg, Int64 | Uint64) => u64.wrapping_neg(),
        (Op::Neg, Float) => (-f).bits(),
        (Op::Neg, Double) => (-d).bits(),
        (Op::Abs, Int) => i.wrapping_abs().bits(),
        (Op::Abs, Int64) => i64.wrapping_abs().bits(),
        (Op::Abs, Float) => f.abs().bits(),
        (Op::Abs, Double) => d.abs().bits(),
        (Op::Sign, Int) => i.signum().bits(),
        (Op::Sign, Int64) => i64.signum().bits(),
        (Op::Sign, Float) => (f32::from(f > 0.0) - f32::from(f < 0.0)).bits(),
        (Op::Sign, Double) => (f64::from(d > 0.0) - f64::from(d < 0.0)).bits(),
        (Op::Rcp, Float) => (1.0 / f).or_nan(f, f).bits(),
        (Op::Rcp, Double) => (1.0 / d).or_nan(d, d).bits(),
        (Op::Rsq, Float) => (1.0 / f.sqrt()).or_nan(f, f).bits(),
        (Op::Rsq, Double) => (1.0 / d.sqrt()).or_nan(d, d).bits(),
        (Op::Sqrt, Float) => f.sqrt().or_nan(f, f).bits(),
        (Op::Sqrt, Double) => d.sqrt().or_nan(d, d).bits(),
        // The logarithms give a NaN back as it is, even a signaling one.
        (Op::Log | Op::Log2, Float) if f.is_nan() => f.bits(),
        (Op::Exp, Float) => f.exp().or_nan(f, f).bits(),
        (Op::Log, Float) => f.ln().or_nan(f, f).bits(),
        (Op::Exp2, Float) => f.exp2().or_nan(f, f).bits(),
        (Op::Log2, Float) => f.log2().or_nan(f, f).bits(),
        (Op::Sin, Float) => f.sin().or_nan(f, f).bits(),
        (Op::Cos, Float) => f.cos().or_nan(f.abs(), f).bits(),
        (Op::Trunc, Float) => f.trunc().bits(),
        (Op::Trunc, Double) => d.trunc().bits(),
        (Op::Ceil, Float) => f.ceil().bits(),
        (Op::Ceil, Double) => d.ceil().bits(),
        (Op::Floor, Float) => f.floor().bits(),
        (Op::Floor, Double) => d.floor().bits(),
        (Op::Fract, Float) => (f - f.floor()).or_nan(f, f).bits(),
        (Op::Fract, Double) => (d - d.floor()).or_nan(d, d).bits(),
        (Op::RoundEven, Float) => f.round_ties_even().bits(),
        (Op::RoundEven, Double) => d.round_ties_even().bits(),
        (Op::Saturate, Float) => clamp(f, 0.0, 1.0).bits(),
        (
            Op::DFdx | Op::DFdxCoarse | Op::DFdxFine | Op::DFdy | Op::DFdyCoarse | Op::DFdyFine,
            Float,
        ) => 0,

        (Op::F2i, Float) => (f as i32).bits(),
        (Op::F2u, Float) => (f as u32).bits(),
        (Op::F2i64, Float) => (f as i64).bits(),
        (Op::F2u64, Float) => f as u64,
        (Op::F2d, Float) => f64::from(f).bits(),
        (Op::F2b, Float) => (f != 0.0).bits(),
        (Op::D2i, Double) => (d as i32).bits(),
        (Op::D2u, Double) => (d as u32).bits(),
        (Op::D2i64, Double) => (d as i64).bits(),
        (Op::D2u64, Double) => d as u64,
        (Op::D2f, Double) => (d as f32).bits(),
        (Op::D2b, Double) => (d != 0.0).bits(),
        (Op::I2f, Int) => (i as f32).bits(),
        (Op::I2d, Int) => f64::from(i).bits(),
        (Op::U2f, Uint) => (u as f32).bits(),
        (Op::U2d, Uint) => f64::from(u).bits(),
        (Op::I642f, Int64) => (i64 as f32).bits(),
        (Op::I642d, Int64) => (i64 as f64).bits(),
        (Op::U642f, Uint64) => (u64 as f32).bits(),
        (Op::U642d, Uint64) => (u64 as f64).bits(),
        (Op::B2f, Bool) => f32::from(value != 0).bits(),
        (Op::B2i, Bool) | (Op::B2i64, Bool) => value,
        (Op::I2b, Int | Uint) | (Op::I642b, Int64) => (value != 0).bits(),
        (Op::I2u | Op::BitcastI2f, Int)
        | (Op::U2i | Op::U2i64 | Op::U2u64 | Op::BitcastU2f, Uint)
        | (Op::BitcastF2i | Op::BitcastF2u, Float)
        | (Op::I642u64 | Op::BitcastI642d, Int64)
        | (Op::U642i64 | Op::BitcastU642d, Uint64) => value,
        (Op::I2i64 | Op::I2u64, Int) => i64::from(i).bits(),
        (Op::I642i | Op::I642u, Int64) | (Op::U642i | Op::U642u, Uint64) => u.bits(),
        // The original passes the bits through a `double`, so only the highest 53 stay.
        (Op::BitcastD2u64, Double) => u64 as f64 as u64,
        (Op::BitcastD2i64, Double) => (i64 as f64 as i64).bits(),

        (Op::BitfieldReverse, Int | Uint) => u.reverse_bits().bits(),
        (Op::BitCount, Int | Uint) => u.count_ones().bits(),
        (Op::FindMsb, Uint) => find_msb(u).bits(),
        (Op::FindMsb, Int) => find_msb(if i < 0 { !u } else { u }).bits(),
        (Op::FindLsb, Int | Uint) if u == 0 => (-1i32).bits(),
        (Op::FindLsb, Int | Uint) => u.trailing_zeros().bits(),
        _ => return None,
    })
}

/// Calculates with the numbers that two components stand for.
macro_rules! numbers {
    ($base:expr, $a:expr, $b:expr, |$x:ident, $y:ident| float $float:expr, integer $integer:expr) => {
        match $base {
            BaseType::Float => {
                let ($x, $y) = (f32::from_bits($a as u32), f32::from_bits($b as u32));
                $float.bits()
            }
            BaseType::Double => {
                let ($x, $y) = (f64::from_bits($a), f64::from_bits($b));
                $float.bits()
            }
            BaseType::Int => {
                let ($x, $y) = ($a as i32, $b as i32);
                $integer.bits()
            }
            BaseType::Uint => {
                let ($x, $y) = ($a as u32, $b as u32);
                $integer.bits()
            }
            BaseType::Int64 => {
                let ($x, $y) = ($a as i64, $b as i64);
                $integer.bits()
            }
            BaseType::Uint64 => {
                let ($x, $y) = ($a, $b);
                $integer.bits()
            }
            _ => return None,
        }
    };
    ($base:expr, $a:expr, $b:expr, |$x:ident, $y:ident| $any:expr) => {
        numbers!($base, $a, $b, |$x, $y| float $any, integer $any)
    };
}

fn binary(op: Op, base: BaseType, a: u64, b: u64) -> Option<u64> {
    Some(match op {
        Op::Add => numbers!(base, a, b, |x, y| float x.plus(y), integer x.wrapping_add(y)),
        Op::Sub => {
            numbers!(base, a, b, |x, y| float (x - y).or_nan(x, y), integer x.wrapping_sub(y))
        }
        Op::Mul => numbers!(base, a, b, |x, y| float x.times(y), integer x.wrapping_mul(y)),
        Op::Div => numbers!(base, a, b, |x, y|
            float (x / y).or_nan(x, y),
            integer if y == 0 { 0 } else { x.wrapping_div(y) }),
        Op::Mod => numbers!(base, a, b, |x, y|
            float (x - y * (x / y).floor()).or_nan(x, y),
            integer if y == 0 { 0 } else { x.wrapping_rem(y) }),
        // Not `min` and `max` of Rust, which treat NaN in another way.
        Op::Min => numbers!(base, a, b, |x, y| if x < y { x } else { y }),
        Op::Max => numbers!(base, a, b, |x, y| if x > y { x } else { y }),
        Op::Less => numbers!(base, a, b, |x, y| (x < y)),
        Op::Gequal => numbers!(base, a, b, |x, y| (x >= y)),
        Op::Equal if base == BaseType::Bool => (a == b).bits(),
        Op::Equal => numbers!(base, a, b, |x, y| (x == y)),
        Op::Nequal if base == BaseType::Bool => (a != b).bits(),
        Op::Nequal => numbers!(base, a, b, |x, y| (x != y)),
        Op::LogicAnd => a & b,
        Op::LogicXor => a ^ b,
        Op::LogicOr => a | b,
        Op::BitAnd => a & b,
        Op::BitXor => a ^ b,
        Op::BitOr => a | b,
        Op::Lshift => match base {
            BaseType::Int | BaseType::Uint => (a as u32).wrapping_shl(b as u32).bits(),
            _ => a.wrapping_shl(b as u32),
        },
        Op::Rshift => match base {
            BaseType::Int => (a as i32).wrapping_shr(b as u32).bits(),
            BaseType::Uint => (a as u32).wrapping_shr(b as u32).bits(),
            BaseType::Int64 => (a as i64).wrapping_shr(b as u32).bits(),
            _ => a.wrapping_shr(b as u32),
        },
        Op::Pow => {
            let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
            x.powf(y).or_nan(y, x).bits()
        }
        Op::Ldexp if base == BaseType::Double => ldexp(f64::from_bits(a), b as i32).bits(),
        Op::Ldexp => ldexp_f32(f32::from_bits(a as u32), b as i32).bits(),
        _ => return None,
    })
}

/// Vectors are a row on the left side and a column on the right side.
fn multiply_matrix(a: &Constant, b: &Constant, values: &mut [u64; 16]) {
    let n = if a.ty.is_vector() {
        1
    } else {
        a.ty.vector_elements as usize
    };
    let m = b.ty.vector_elements as usize;
    for j in 0..b.ty.matrix_columns as usize {
        for i in 0..n {
            values[i + n * j] = if a.ty.is_double() {
                (0..m)
                    .fold(0f64, |sum, k| {
                        sum.plus(a.f64(i + n * k).times(b.f64(k + m * j)))
                    })
                    .bits()
            } else {
                (0..m)
                    .fold(0f32, |sum, k| {
                        sum.plus(a.f32(i + n * k).times(b.f32(k + m * j)))
                    })
                    .bits()
            };
        }
    }
}

/// Gives `low` for NaN.
fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value > low {
        if value > high { high } else { value }
    } else {
        low
    }
}

fn pack(op: Op, value: &Constant, count: usize) -> u64 {
    let bits = 32 / count;
    let mut packed = 0;
    for i in 0..count {
        let x = value.f32(i);
        let scaled = |low, scale: f32| (clamp(x, low, 1.0) * scale).round_ties_even() as i32 as u32;
        let part = match op {
            Op::PackSnorm2x16 => scaled(-1.0, 32767.0),
            Op::PackSnorm4x8 => scaled(-1.0, 127.0),
            Op::PackUnorm2x16 => scaled(0.0, 65535.0),
            Op::PackUnorm4x8 => scaled(0.0, 255.0),
            _ => float_to_half(x).into(),
        };
        packed |= (part & ((1 << bits) - 1)) << (bits * i);
    }
    packed.bits()
}

fn unpack(op: Op, packed: u32, values: &mut [u64]) {
    let bits = 32 / values.len();
    for (i, value) in values.iter_mut().enumerate() {
        let part = packed >> (bits * i);
        *value = match op {
            Op::UnpackSnorm2x16 => clamp(f32::from(part as i16) / 32767.0, -1.0, 1.0),
            Op::UnpackSnorm4x8 => clamp(f32::from(part as i8) / 127.0, -1.0, 1.0),
            Op::UnpackUnorm2x16 => f32::from(part as u16) / 65535.0,
            Op::UnpackUnorm4x8 => f32::from(part as u8) / 255.0,
            _ => half_to_float(part as u16),
        }
        .bits();
    }
}

/// Rounds to the nearest half float, and to the even one of two that are equally near.
#[doc(alias = "_mesa_float_to_half")]
fn float_to_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 31) << 15;
    let exponent = (bits >> 23 & 0xff) as i32 - 127;
    let mantissa = bits & 0x7f_ffff;
    // Rounding up can carry into the exponent, which gives the right number too.
    let half = if exponent == 128 && mantissa != 0 {
        31 << 10 | 1
    } else if exponent > 15 {
        31 << 10
    } else if exponent < -14 {
        (value.abs() * (1 << 24) as f32).round_ties_even() as u32
    } else {
        let rounded = (mantissa as f32 / (1 << 13) as f32).round_ties_even() as u32;
        (((exponent + 15) as u32) << 10) + rounded
    };
    (sign | half) as u16
}

#[doc(alias = "_mesa_half_to_float")]
fn half_to_float(half: u16) -> f32 {
    let sign = u32::from(half >> 15) << 31;
    let exponent = u32::from(half >> 10 & 0x1f);
    let mantissa = u32::from(half & 0x3ff);
    let magnitude = match (exponent, mantissa) {
        (0, _) => (mantissa as f32 / (1 << 24) as f32).to_bits(),
        (31, 0) => 0xff << 23,
        (31, _) => 0xff << 23 | 1,
        _ => (exponent + 112) << 23 | mantissa << 13,
    };
    f32::from_bits(sign | magnitude)
}

/// The position of the highest bit that is set, -1 if there is none.
fn find_msb(value: u32) -> i32 {
    31 - value.leading_zeros() as i32
}

/// `value * 2^exponent`, or a zero with the same sign if that is not a normal number.
#[doc(alias = "ldexp_flush_subnormal")]
fn ldexp(value: f64, exponent: i32) -> f64 {
    const MANTISSA: u64 = (1 << 52) - 1;
    let flushed = 0f64.copysign(value);
    if value == 0.0 || !value.is_finite() {
        return flushed;
    }
    // Makes a normal number out of a subnormal one.
    let (value, exponent) = if value.is_subnormal() {
        (value * (1u64 << 63) as f64, i64::from(exponent) - 63)
    } else {
        (value, i64::from(exponent))
    };
    let bits = value.to_bits();
    match (bits >> 52 & 0x7ff) as i64 + exponent {
        e @ 1..=2046 => f64::from_bits(bits & !(0x7ff << 52) | (e as u64) << 52),
        // Rounds up to the smallest normal number.
        0 if bits & MANTISSA == MANTISSA => f64::MIN_POSITIVE.copysign(value),
        _ => flushed,
    }
}

#[doc(alias = "ldexpf_flush_subnormal")]
fn ldexp_f32(value: f32, exponent: i32) -> f32 {
    // Exact in a `double` for all exponents that can give a normal number.
    let result = ldexp(value.into(), exponent.clamp(-600, 600)) as f32;
    if result.is_normal() {
        result
    } else {
        0f32.copysign(value)
    }
}

fn extract_bits(base: BaseType, value: u32, offset: i32, bits: i32) -> u32 {
    if bits <= 0 || offset < 0 || offset.wrapping_add(bits) > 32 {
        return 0;
    }
    let value = value.wrapping_shl(32u32.wrapping_sub(bits as u32).wrapping_sub(offset as u32));
    let unused = 32u32.wrapping_sub(bits as u32);
    if base == BaseType::Int {
        (value as i32).wrapping_shr(unused) as u32
    } else {
        value.wrapping_shr(unused)
    }
}

fn insert_bits(base: u32, insert: u32, offset: i32, bits: i32) -> u32 {
    if bits == 0 {
        return base;
    }
    if bits < 0 || offset < 0 || offset.wrapping_add(bits) > 32 {
        return 0;
    }
    let mask = 1u64.wrapping_shl(bits as u32).wrapping_sub(1);
    let mask = mask.wrapping_shl(offset as u32) as u32;
    base & !mask | insert.wrapping_shl(offset as u32) & mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Assign, Function, build::*};

    fn value(value: Rvalue) -> Constant {
        value.evaluate(&Ir::default()).unwrap()
    }

    #[test]
    fn numbers() {
        assert_eq!(value(f2u(-3.5f32)).u32(0), 0);
        assert_eq!(value(f2i(1e20f32)).i32(0), i32::MAX);
        assert_eq!(value(div(i32::MIN, -1)).i32(0), i32::MIN);
        assert_eq!(value(div(5u32, 0u32)).u32(0), 0);
        assert_eq!(value(lshift(1, 33)).i32(0), 2);
        assert_eq!(value(sign(f32::NAN)).f32(0), 0.0);
        assert_eq!(value(min2(1f32, f32::NAN)).f32(0).to_bits(), 0x7fc0_0000);
        assert_eq!(value(min2(f32::NAN, 1f32)).f32(0), 1.0);
        assert_eq!(value(unop(Op::FindLsb, 0)).i32(0), -1);
        assert_eq!(value(unop(Op::FindLsb, 24)).i32(0), 3);
        assert_eq!(value(unop(Op::FindMsb, -1)).i32(0), -1);
        assert_eq!(
            value(crate::build::bitfield_insert(0u32, u32::MAX, 4, 8)).u32(0),
            0xff0
        );
        assert_eq!(value(bitfield_extract(0x80, 4, 4)).i32(0), -8);
        assert!(imul_high(1, 1).evaluate(&Ir::default()).is_none());
    }

    #[test]
    fn the_first_nan_stays() {
        let [a, b] = [0x7fc0_0001, 0xffc0_0002].map(f32::from_bits);
        assert_eq!(value(add(a, b)).f32(0).to_bits(), 0x7fc0_0001);
        assert_eq!(value(add(b, a)).f32(0).to_bits(), 0xffc0_0002);
        assert_eq!(
            value(mul(0f32, f32::INFINITY)).f32(0).to_bits(),
            0x7fc0_0000
        );
        assert_eq!(value(sqrt(-1f32)).f32(0).to_bits(), 0x7fc0_0000);
    }

    #[test]
    fn products_are_rounded() {
        let x = 1.0 + 1f32 / 4096.0;
        assert_eq!(value(fma(x, x, -1f32)).f32(0), 1.0 / 2048.0);
    }

    #[test]
    fn small_results_of_ldexp() {
        let ldexp = |x: f32, e| value(binop(Op::Ldexp, x, e)).f32(0);
        assert_eq!(ldexp(1.5, 3), 12.0);
        assert_eq!(ldexp(1.0, -127), 0.0);
        assert_eq!(ldexp(f32::from_bits(1), 149), 1.0);
        assert_eq!(ldexp(f32::from_bits(0x3fff_ffff), -127), f32::MIN_POSITIVE);
        assert_eq!(ldexp(1.0, i32::MAX), 0.0);
    }

    #[test]
    fn half_floats() {
        for half in 0..=u16::MAX {
            let float = half_to_float(half);
            if !float.is_nan() {
                assert_eq!(float_to_half(float), half);
            }
        }
        assert_eq!(float_to_half(65519.0), 0x7bff);
        assert_eq!(float_to_half(65520.0), 0x7c00);
        assert_eq!(float_to_half(f32::NAN), 0x7c01);
    }

    #[test]
    fn matrices() {
        let m = Constant::from_values(
            Type::MAT3X2,
            [1f32, 2.0, 3.0, 4.0, 5.0, 6.0].map(Constant::from).into(),
        );
        let v = value(mul(m.clone(), Constant::floats(1.0, 3)));
        assert_eq!((v.ty, v.f32(0), v.f32(1)), (Type::VEC2, 9.0, 12.0));
        let column = value(Rvalue::index(m, 2));
        assert_eq!(
            (column.ty, column.f32(0), column.f32(1)),
            (Type::VEC2, 5.0, 6.0)
        );
    }

    #[test]
    fn functions() {
        let mut ir = Ir::default();
        let function = ir.add_function(Function::new("f"));
        let sig = ir.add_signature(function, Type::VEC2);
        let x = ir.new_var(Type::FLOAT, "x", VarMode::FunctionIn);
        let t = ir.new_var(Type::VEC2, "t", VarMode::Temporary);
        let body = ir[sig].body;
        ir[sig].parameters.push(x);
        ir[sig].is_builtin = true;
        ir.declare(body, t);
        let set = Assign::with_mask(ir.deref(t), ir.deref(x), None, 2);
        ir.emit(body, Inst::Assign(set));
        let then = ir.new_list();
        ir.emit(then, Inst::Return(Some(ir.deref(t).into())));
        let otherwise = ir.new_list();
        let condition = greater(ir.deref(x), 0f32);
        ir.emit(body, Inst::If(condition, then, otherwise));
        let result = ir.evaluate_call(sig, &[2f32.into()]).unwrap();
        assert_eq!((result.f32(0), result.f32(1)), (0.0, 2.0));
        assert!(ir.evaluate_call(sig, &[(-2f32).into()]).is_none());
        assert!(ir.evaluate_call(sig, &[ir.deref(x).into()]).is_none());
    }
}
