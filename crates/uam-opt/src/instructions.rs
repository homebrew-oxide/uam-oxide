// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::*;
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Constant, Expr, Ir, NodeId, Op, Rvalue};
use uam_types::{BaseType, Type};

/// What [`lower_instructions`] does. It always takes `dot` and `lrp` of `double` apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lower {
    /// `a - b` becomes `a + -b`, for the other optimizations.
    #[doc(alias = "SUB_TO_ADD_NEG")]
    Subtraction,
    /// Everything that the code generator does not have: division and modulo of floating point
    /// numbers, `exp`, `log`, `ldexp`, `frexp` of `double`, and carry and borrow.
    #[doc(alias = "MOD_TO_FLOOR")]
    #[doc(alias = "FDIV_TO_MUL_RCP")]
    #[doc(alias = "EXP_TO_EXP2")]
    #[doc(alias = "LOG_TO_LOG2")]
    #[doc(alias = "LDEXP_TO_ARITH")]
    #[doc(alias = "DFREXP_DLDEXP_TO_ARITH")]
    #[doc(alias = "CARRY_TO_ARITH")]
    #[doc(alias = "BORROW_TO_ARITH")]
    Missing,
}

/// Replaces operations by simpler ones.
pub fn lower_instructions(ir: &mut Ir, what: Lower) -> bool {
    let mut v = LowerInstructions {
        what,
        progress: false,
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct LowerInstructions {
    what: Lower,
    progress: bool,
}

impl VisitorMut for LowerInstructions {
    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        let Rvalue::Expr(e) = value else {
            return Flow::Continue;
        };
        if lower(self.what, ir, at.node, e) {
            self.progress = true;
        }
        Flow::Continue
    }
}

fn component(value: impl Into<Rvalue>, i: u32) -> Rvalue {
    Rvalue::swizzle(value, [i as u8, 0, 0, 0], 1)
}

/// Takes the operands out of an expression.
fn take<const N: usize>(e: &mut Expr) -> [Rvalue; N] {
    let mut operands = std::mem::take(&mut e.operands).into_iter();
    std::array::from_fn(|_| operands.next().unwrap_or(Rvalue::Error))
}

fn lower(what: Lower, ir: &mut Ir, at: NodeId, e: &mut Expr) -> bool {
    let missing = what == Lower::Missing;
    let is_double = e.operands.first().is_some_and(|o| o.ty().is_double());
    match e.op {
        Op::Dot if is_double => double_dot_to_fma(ir, at, e),
        Op::Lrp if is_double => double_lrp(ir, e),
        Op::Sub if what == Lower::Subtraction => {
            let [a, b] = take(e);
            e.op = Op::Add;
            e.operands = vec![a, Rvalue::expr(Op::Neg, b.ty(), vec![b])];
        }
        Op::Div if missing && e.operands[1].ty().is_float() => {
            let [a, b] = take(e);
            e.op = Op::Mul;
            e.operands = vec![a, Rvalue::expr(Op::Rcp, b.ty(), vec![b])];
        }
        Op::Exp if missing => {
            let [a] = take(e);
            e.op = Op::Exp2;
            let log2_e = std::f64::consts::LOG2_E as f32;
            e.operands = vec![Rvalue::expr(Op::Mul, a.ty(), vec![a, log2_e.into()])];
        }
        Op::Log if missing => {
            let [a] = take(e);
            e.op = Op::Mul;
            let factor = (1.0 / std::f64::consts::LOG2_E) as f32;
            e.operands = vec![Rvalue::expr(Op::Log2, a.ty(), vec![a]), factor.into()];
        }
        Op::Mod if missing && (e.ty.is_float() || e.ty.is_double()) => mod_to_floor(ir, at, e),
        Op::Ldexp if missing && e.ty.is_float() => ldexp_to_arith(ir, at, e),
        Op::Ldexp if missing && e.ty.is_double() => double_ldexp_to_arith(ir, at, e),
        Op::FrexpExp if missing && is_double => double_frexp_exp_to_arith(ir, at, e),
        Op::FrexpSig if missing && is_double => double_frexp_sig_to_arith(ir, at, e),
        Op::Carry if missing => {
            let [a, b] = take(e);
            let copy = ir.copy_value(&a);
            e.op = Op::I2u;
            e.operands = vec![b2i(less(add(a, b), copy))];
        }
        Op::Borrow if missing => {
            let [a, b] = take(e);
            e.op = Op::I2u;
            e.operands = vec![b2i(less(a, b))];
        }
        _ => return false,
    }
    true
}

fn double_dot_to_fma(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [a, b] = take(e);
    let mut to = Emitter::before(ir, at);
    let sum = to.temp(a.ty().base_type());
    let last = a.ty().components() - 1;
    for i in (1..=last).rev() {
        let a = component(to.ir.copy_value(&a), i);
        let b = component(to.ir.copy_value(&b), i);
        to.set(sum, if i == last { mul(a, b) } else { fma(a, b, sum) });
    }
    e.op = Op::Fma;
    e.operands = vec![component(a, 0), component(b, 0), sum.into()];
}

/// `x * (1 - a) + y * a`
fn double_lrp(ir: &Ir, e: &mut Expr) {
    let [x, y, a] = take(e);
    let count = u32::from(x.ty().vector_elements);
    let one = Constant::doubles(1.0, a.ty().vector_elements.into());
    let components = if a.ty().vector_elements == 1 {
        [0; 4]
    } else {
        [0, 1, 2, 3]
    };
    let rest = mul(sub(one, ir.copy_value(&a)), x);
    e.op = Op::Fma;
    e.operands = vec![Rvalue::swizzle(a, components, count), y, rest];
}

/// `x - y * floor(x / y)`
fn mod_to_floor(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [a, b] = take(e);
    let mut to = Emitter::before(ir, at);
    let x = to.temp(a.ty());
    let y = to.temp(b.ty());
    to.set(x, a);
    to.set(y, b);
    let quotient = if e.ty.is_float() {
        let rcp = Rvalue::expr(Op::Rcp, y.ty, vec![y.into()]);
        Rvalue::expr(Op::Mul, x.ty, vec![x.into(), rcp])
    } else {
        Rvalue::expr(Op::Div, x.ty, vec![x.into(), y.into()])
    };
    let floor = Rvalue::expr(Op::Floor, x.ty, vec![quotient]);
    e.op = Op::Sub;
    e.operands = vec![x.into(), mul(y, floor)];
}

fn ldexp_to_arith(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [value, exponent] = take(e);
    let n = u32::from(e.ty.vector_elements);
    let (ivec, uvec, bvec) = (Type::ivec(n), Type::uvec(n), Type::bvec(n));
    let int = |value| Constant::ints(value, n);
    let uint = |value| Constant::uints(value, n);
    let mut to = Emitter::before(ir, at);

    let x = to.temp(e.ty);
    to.set(x, value);
    let exp = to.temp(ivec);
    to.set(exp, exponent);
    let extracted = to.temp(ivec);
    to.set(extracted, rshift(bitcast_f2i(abs(x)), int(23)));
    let resulting = to.temp(ivec);
    to.set(resulting, min2(add(extracted, exp), int(255)));
    let sign_mantissa = to.temp(uvec);
    to.set(sign_mantissa, bit_and(bitcast_f2u(x), uint(0x807f_ffff)));

    // Infinity and NaN stay, numbers that are too small become zero.
    let flush = to.temp(bvec);
    to.set(flush, lequal(min2(resulting, extracted), int(0)));
    to.set(resulting, csel(flush, int(0), resulting));
    let zero_mantissa = to.temp(bvec);
    to.set(zero_mantissa, logic_or(flush, equal(resulting, int(255))));
    let sign = bit_and(sign_mantissa, uint(0x8000_0000));
    to.set(sign_mantissa, csel(zero_mantissa, sign, sign_mantissa));
    let result = to.temp(uvec);
    let bits = bitfield_insert(sign_mantissa, i2u(resulting), uint(23), uint(8));
    to.set(result, bits);

    e.op = Op::Csel;
    e.operands = vec![gequal(extracted, int(255)), x.into(), bitcast_u2f(result)];
}

fn double_ldexp_to_arith(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [value, exponent] = take(e);
    let n = u32::from(e.ty.vector_elements);
    let (ivec, bvec) = (Type::ivec(n), Type::bvec(n));
    let int = |value| Constant::ints(value, n);
    let mut to = Emitter::before(ir, at);

    let x = to.temp(e.ty);
    to.set(x, value);
    let exp = to.temp(ivec);
    to.set(exp, exponent);
    let mut frexp = Expr {
        op: Op::FrexpExp,
        ty: ivec,
        operands: vec![x.into()],
    };
    double_frexp_exp_to_arith(to.ir, at, &mut frexp);
    let extracted = to.temp(ivec);
    to.set(extracted, add(Rvalue::Expr(frexp), int(1022)));
    let resulting = to.temp(ivec);
    to.set(resulting, add(extracted, exp));

    // Zero with the sign of x, built from its halves.
    let zero = to.temp(e.ty);
    for i in 0..n {
        let halves = to.temp(Type::UVEC2);
        to.set(halves, unop(Op::UnpackDouble2x32, component(x, i)));
        to.set_masked(halves, bit_and(swizzle_y(halves), 0x8000_0000u32), 2);
        to.set_masked(halves, 0u32, 1);
        to.set_masked(zero, unop(Op::PackDouble2x32, halves), 1 << i);
    }
    let valid = to.temp(bvec);
    to.set(valid, gequal(resulting, int(1)));
    to.set(x, csel(valid, x, zero));
    to.set(resulting, csel(valid, resulting, int(0)));

    e.op = Op::Vector;
    e.operands.clear();
    for i in 0..n {
        let halves = to.temp(Type::UVEC2);
        to.set(halves, unop(Op::UnpackDouble2x32, component(x, i)));
        let high = bitfield_insert(
            swizzle_y(halves),
            i2u(component(resulting, i)),
            20u32,
            11u32,
        );
        to.set_masked(halves, high, 2);
        e.operands.push(unop(Op::PackDouble2x32, halves));
    }
}

fn double_frexp_sig_to_arith(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [value] = take(e);
    let n = u32::from(e.ty.vector_elements);
    let mut to = Emitter::before(ir, at);

    let not_zero = to.temp(Type::bvec(n));
    let absolute = abs(to.ir.copy_value(&value));
    to.set(not_zero, nequal(absolute, Constant::doubles(0.0, n)));
    e.op = Op::Vector;
    for i in 0..n {
        let bits = to.temp(Type::UINT);
        let halves = to.temp(Type::UVEC2);
        let x = component(to.ir.copy_value(&value), i);
        to.set(halves, unop(Op::UnpackDouble2x32, x));
        to.set(bits, swizzle_y(halves));
        to.set(bits, bit_and(bits, 0x800f_ffffu32));
        // The exponent of numbers from 0.5 to 1.
        let exponent = csel(component(not_zero, i), 0x3fe0_0000u32, 0u32);
        to.set(bits, bit_or(bits, exponent));
        to.set_masked(halves, bits, 2);
        e.operands.push(unop(Op::PackDouble2x32, halves));
    }
}

fn double_frexp_exp_to_arith(ir: &mut Ir, at: NodeId, e: &mut Expr) {
    let [value] = take(e);
    let n = u32::from(e.ty.vector_elements);
    let absolute = abs(value);
    let mut to = Emitter::before(ir, at);

    let not_zero = to.temp(Type::numeric(BaseType::Bool, n, 1));
    let high = to.temp(Type::uvec(n));
    let copy = to.ir.copy_value(&absolute);
    to.set(not_zero, nequal(copy, Constant::doubles(0.0, n)));
    for i in 0..n {
        let x = component(to.ir.copy_value(&absolute), i);
        let halves = unop(Op::UnpackDouble2x32, x);
        to.set_masked(high, swizzle_y(halves), 1 << i);
    }
    let exponent = u2i(rshift(high, Constant::ints(20, n)));
    e.op = Op::Csel;
    e.operands = vec![
        not_zero.into(),
        add(Constant::ints(-1022, n), exponent),
        Constant::ints(0, n).into(),
    ];
}
