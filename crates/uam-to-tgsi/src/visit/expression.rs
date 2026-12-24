// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::{Expr, Op, Rvalue};
use uam_tgsi::{Opcode, mask};
use uam_types::{BaseType, Type};

use super::Visitor;
use super::emit::RESOURCE_ADDRESS;
use crate::Error;
use crate::reg::{Dst, File, Src, Swizzle};

/// The state that says whether the picture is upside down.
#[doc(alias = "STATE_FB_WPOS_Y_TRANSFORM")]
const WPOS_Y_TRANSFORM: [i16; 5] = [144, 157, 0, 0, 0];

impl Visitor<'_> {
    pub(super) fn expression(&mut self, expr: &Expr) -> Result<Src, Error> {
        if !self.precise
            && expr.op == Op::Add
            && let Some(result) = self.multiply_add(expr)?
        {
            self.own_tail = Some(self.code.instructions.len() - 1);
            return Ok(result);
        }
        let mut operands = Vec::with_capacity(expr.operands.len());
        for operand in &expr.operands {
            operands.push(self.value(operand)?);
        }
        let start = self.code.instructions.len();
        let result = self.operation(expr, operands)?;
        let end = self.code.instructions.len();
        self.own_tail = (end > start).then(|| end - 1);
        Ok(result)
    }

    /// Emits a sum with a product as one operation.
    #[doc(alias = "try_emit_mad")]
    fn multiply_add(&mut self, expr: &Expr) -> Result<Option<Src>, Error> {
        let [x, y] = expr.operands.as_slice() else {
            return Ok(None);
        };
        if expr.ty.is_integer_64() {
            return Ok(None);
        }
        let product = |value: &'_ Rvalue| value.as_expr().is_some_and(|e| e.op == Op::Mul);
        let (product, other) = if product(y) {
            (y, x)
        } else if product(x) {
            (x, y)
        } else {
            return Ok(None);
        };
        let mut factors = product.operands().into_iter();
        let (Some(a), Some(b)) = (factors.next(), factors.next()) else {
            return Ok(None);
        };
        let src = [self.value(a)?, self.value(b)?, self.value(other)?];
        let result = self.temporary(expr.ty)?;
        self.emit(Opcode::Mad, whole(&result, expr.ty), src)?;
        Ok(Some(result))
    }

    #[doc(alias = "visit_expression")]
    #[inline(never)]
    fn operation(&mut self, expr: &Expr, mut operands: Vec<Src>) -> Result<Src, Error> {
        let types: Vec<_> = expr.operands.iter().map(Rvalue::ty).collect();
        let elements = |i: usize| types.get(i).map(|ty: &Type| ty.vector_elements);
        let mut count = elements(0).unwrap_or(0);
        let splat = |src: &mut Src| src.swizzle = src.swizzle.scalar(0);
        if let Some(second) = elements(1)
            && !matches!(expr.op, Op::InterpolateAtOffset | Op::InterpolateAtSample)
        {
            if count > second {
                splat(&mut operands[1]);
            } else if count < second {
                splat(&mut operands[0]);
            }
            count = count.max(second);
        }
        if elements(2).is_some_and(|third| third != count) {
            splat(&mut operands[2]);
        }

        // Every operation has at most four operands.
        operands.resize(4, Src::undefined());
        let [a, b, c, d] =
            <[Src; 4]>::try_from(operands).map_err(|_| Error::Invalid("operation"))?;
        let result = self.temporary(expr.ty)?;
        let dst = whole(&result, expr.ty);

        let op = match expr.op {
            Op::Neg if expr.ty.is_integer_64() => Opcode::I64neg,
            Op::Neg => match expr.ty.base {
                BaseType::Int | BaseType::Uint => Opcode::Ineg,
                BaseType::Double => Opcode::Dneg,
                _ => return Ok(a.negated()),
            },
            Op::Abs if expr.ty.is_integer_64() => Opcode::I64abs,
            Op::Abs => match expr.ty.base {
                BaseType::Float => {
                    self.emit(Opcode::Mov, dst, [a.absolute()])?;
                    return Ok(result);
                }
                BaseType::Double => Opcode::Dabs,
                _ => Opcode::Iabs,
            },
            Op::LogicNot | Op::BitNot => Opcode::Not,
            Op::Sign => Opcode::Ssg,
            Op::Add => Opcode::Add,
            Op::Mul => Opcode::Mul,
            Op::Div => Opcode::Div,
            Op::Mod if !expr.ty.is_float() => Opcode::Mod,
            Op::Less => Opcode::Slt,
            Op::Gequal => Opcode::Sge,
            Op::Equal => Opcode::Seq,
            Op::Nequal => Opcode::Sne,
            Op::LogicXor | Op::BitXor => Opcode::Xor,
            Op::LogicOr | Op::BitOr => Opcode::Or,
            Op::LogicAnd | Op::BitAnd => Opcode::And,
            Op::Min => Opcode::Min,
            Op::Max => Opcode::Max,
            Op::ImulHigh => Opcode::ImulHi,
            Op::Trunc => Opcode::Trunc,
            Op::Ceil => Opcode::Ceil,
            Op::Floor => Opcode::Flr,
            Op::Fract => Opcode::Frc,
            Op::RoundEven => Opcode::Round,
            Op::DFdx | Op::DFdxCoarse => Opcode::Ddx,
            Op::DFdxFine => Opcode::DdxFine,
            Op::I2f => Opcode::I2f,
            Op::U2f => Opcode::U2f,
            Op::F2i => Opcode::F2i,
            Op::F2u => Opcode::F2u,
            Op::D2f => Opcode::D2f,
            Op::F2d => Opcode::F2d,
            Op::D2i => Opcode::D2i,
            Op::I2d => Opcode::I2d,
            Op::D2u => Opcode::D2u,
            Op::U2d => Opcode::U2d,
            Op::I642f => Opcode::I642f,
            Op::U642f => Opcode::U642f,
            Op::I642d => Opcode::I642d,
            Op::U642d => Opcode::U642d,
            Op::I2i64 | Op::I2u64 => Opcode::I2i64,
            Op::F2i64 => Opcode::F2i64,
            Op::F2u64 => Opcode::F2u64,
            Op::D2i64 => Opcode::D2i64,
            Op::D2u64 => Opcode::D2u64,
            Op::BitfieldExtract => Opcode::Ibfe,
            Op::BitfieldInsert => Opcode::Bfi,
            Op::BitfieldReverse => Opcode::Brev,
            Op::BitCount => Opcode::Popc,
            Op::FindMsb => Opcode::Imsb,
            Op::FindLsb => Opcode::Lsb,
            Op::Fma => Opcode::Fma,
            Op::Csel => Opcode::Ucmp,
            Op::PackHalf2x16 => Opcode::Pk2h,
            Op::UnpackHalf2x16 => Opcode::Up2h,
            Op::InterpolateAtCentroid => Opcode::InterpCentroid,
            Op::InterpolateAtSample => Opcode::InterpSample,
            Op::Ldexp if types[0].is_double() => Opcode::Dldexp,
            Op::Ldexp => Opcode::Ldexp,
            Op::SubroutineToInt
            | Op::PackDouble2x32
            | Op::UnpackDouble2x32
            | Op::PackInt2x32
            | Op::UnpackInt2x32
            | Op::PackUint2x32
            | Op::UnpackUint2x32
            | Op::PackSampler2x32
            | Op::UnpackSampler2x32
            | Op::PackImage2x32
            | Op::UnpackImage2x32 => Opcode::Mov,

            Op::Rcp => return self.scalar(Opcode::Rcp, result, &dst, &a, None),
            Op::Rsq => return self.scalar(Opcode::Rsq, result, &dst, &a, None),
            Op::Sqrt => return self.scalar(Opcode::Sqrt, result, &dst, &a, None),
            Op::Exp2 => return self.scalar(Opcode::Ex2, result, &dst, &a, None),
            Op::Log2 => return self.scalar(Opcode::Lg2, result, &dst, &a, None),
            Op::Sin => return self.scalar(Opcode::Sin, result, &dst, &a, None),
            Op::Cos => return self.scalar(Opcode::Cos, result, &dst, &a, None),
            Op::Pow => return self.scalar(Opcode::Pow, result, &dst, &a, Some(&b)),

            // These only change how the bits are read.
            Op::I2u | Op::U2i | Op::I642u64 | Op::U642i64 => return Ok(a.with_ty(expr.ty.base)),
            Op::BitcastI2f
            | Op::BitcastU2f
            | Op::BitcastU642d
            | Op::BitcastI642d
            | Op::BitcastD2i64
            | Op::BitcastD2u64 => return Ok(a.with_ty(expr.ty.base)),
            Op::BitcastF2i | Op::BitcastF2u => {
                if !a.negate && !a.abs {
                    return Ok(a.with_ty(expr.ty.base));
                }
                Opcode::Mov
            }

            Op::Saturate => {
                let index = self.emit(Opcode::Mov, dst, [a])?;
                self.code.instructions[index].saturate = true;
                return Ok(result);
            }
            Op::Sub => {
                self.emit(Opcode::Add, dst, [a, b.negated()])?;
                return Ok(result);
            }
            Op::Lrp => {
                self.emit(Opcode::Lrp, dst, [c, b, a])?;
                return Ok(result);
            }
            Op::B2f => {
                let one = self.float(1.0)?;
                self.emit(Opcode::And, dst, [a, one])?;
                return Ok(result);
            }
            Op::B2i => {
                let one = self.int(1)?;
                self.emit(Opcode::And, dst, [a, one])?;
                return Ok(result);
            }
            Op::F2b => {
                let zero = self.float(0.0)?;
                self.emit(Opcode::Sne, dst, [a, zero])?;
                return Ok(result);
            }
            Op::D2b => {
                let zero = self.zero_64bit(BaseType::Double)?;
                self.emit(Opcode::Sne, dst, [a, zero])?;
                return Ok(result);
            }
            Op::I2b => {
                let zero = self.int(0)?;
                self.emit(Opcode::Usne, dst, [a, zero])?;
                return Ok(result);
            }
            Op::I642b => {
                let zero = self.zero_64bit(BaseType::Int64)?;
                self.emit(Opcode::U64sne, dst, [a, zero])?;
                return Ok(result);
            }
            Op::Noise => {
                let half = self.float(0.5)?;
                self.emit(Opcode::Mov, dst, [half])?;
                return Ok(result);
            }
            Op::Dot => match types[0].vector_elements {
                2 => Opcode::Dp2,
                3 => Opcode::Dp3,
                _ => Opcode::Dp4,
            },
            Op::AllEqual | Op::AnyNequal => {
                return self.compare_vectors(expr, result, dst, a, b);
            }
            Op::Lshift | Op::Rshift => {
                let op = if expr.op == Op::Lshift {
                    Opcode::Shl
                } else {
                    Opcode::Ishr
                };
                let mut shift = b;
                if a.ty.is_64bit() {
                    let wide = Type::numeric(BaseType::Uint64, types[1].components(), 1);
                    let wide = self.temporary(wide)?;
                    self.emit(Opcode::U2i64, wide.clone().into(), [shift])?;
                    shift = wide;
                }
                self.emit(op, dst, [a, shift])?;
                return Ok(result);
            }
            Op::DFdy | Op::DFdyCoarse | Op::DFdyFine => {
                let transform = self.y_transform()?;
                let temp = self.temporary(Type::VEC4)?;
                self.emit(Opcode::Mul, temp.clone().into(), [transform, a])?;
                let op = if expr.op == Op::DFdyFine {
                    Opcode::DdyFine
                } else {
                    Opcode::Ddy
                };
                self.emit(op, dst, [temp])?;
                return Ok(result);
            }
            Op::InterpolateAtOffset => {
                let transform = self.y_transform()?;
                let temp = self.temporary(Type::VEC2)?;
                let offset = Dst::from(temp.clone());
                self.emit(Opcode::Mov, offset.clone(), [b.clone()])?;
                self.emit(Opcode::Mul, offset.masked(mask::Y), [transform, b])?;
                self.emit(Opcode::InterpOffset, dst, [a, temp])?;
                return Ok(result);
            }
            Op::UboLoad => return self.load_uniform(expr, result, dst, a, b),
            Op::GetBufferSize => {
                let known = expr.operands[0].as_constant();
                let index = known.map_or(0, |c| c.i32(0));
                let mut buffer = Src::new(File::Buffer, index, BaseType::Uint);
                if known.is_none() {
                    self.emit_address(RESOURCE_ADDRESS, a.clone())?;
                    buffer.reladdr = Some(Box::new(a));
                }
                let index = self.emit(Opcode::Resq, dst, [])?;
                self.code.instructions[index].resource = buffer;
                return Ok(result);
            }
            Op::U2i64 | Op::U2u64 | Op::B2i64 => {
                return self.extend_to_64bit(expr.op == Op::B2i64, a, count);
            }
            Op::I642i | Op::U642i | Op::U642u | Op::I642u => {
                return self.low_words(expr.ty.base, a, count);
            }
            _ => return Err(Error::Invalid(expr.op.name())),
        };
        self.emit(op, dst, [a, b, c, d])?;
        Ok(result)
    }

    fn scalar(
        &mut self,
        op: Opcode,
        result: Src,
        dst: &Dst,
        a: &Src,
        b: Option<&Src>,
    ) -> Result<Src, Error> {
        self.emit_scalar(op, dst, a, b)?;
        Ok(result)
    }

    #[doc(alias = "_mesa_add_state_reference")]
    fn y_transform(&mut self) -> Result<Src, Error> {
        let index = self.code.params.state(WPOS_Y_TRANSFORM)?;
        let src = Src::new(File::StateVar, index as i32, BaseType::Float);
        Ok(src.swizzled(Swizzle::X))
    }

    /// Compares each component and combines the results.
    fn compare_vectors(
        &mut self,
        expr: &Expr,
        result: Src,
        dst: Dst,
        a: Src,
        b: Src,
    ) -> Result<Src, Error> {
        let equal = expr.op == Op::AllEqual;
        let (compare, combine) = if equal {
            (Opcode::Seq, Opcode::And)
        } else {
            (Opcode::Sne, Opcode::Or)
        };
        let [first, second] = expr.operands.as_slice() else {
            return Err(Error::Invalid(expr.op.name()));
        };
        if !first.ty().is_vector() && !second.ty().is_vector() {
            self.emit(compare, dst, [a, b])?;
            return Ok(result);
        }
        let temp = self.temporary(Type::UVEC4)?;
        // `all(x)` and `any(x)` are comparisons with a constant.
        let already_bool = first.ty().is_boolean()
            && if equal {
                second.is_one()
            } else {
                second.is_zero()
            };
        if already_bool {
            self.emit(Opcode::Mov, temp.clone().into(), [a])?;
        } else {
            self.emit(compare, temp.clone().into(), [a, b])?;
        }
        let mut combine = |dst: Dst, x: Swizzle, y: Swizzle| {
            let (x, y) = (temp.clone().swizzled(x), temp.clone().swizzled(y));
            self.emit(combine, dst, [x, y])
        };
        let part = Dst::from(temp.clone());
        match first.ty().vector_elements {
            3 => {
                combine(part.masked(mask::Y), Swizzle::Y, Swizzle::Z)?;
            }
            4 => {
                combine(part.clone().masked(mask::X), Swizzle::X, Swizzle::Y)?;
                combine(part.masked(mask::Y), Swizzle::Z, Swizzle::W)?;
            }
            _ => {}
        }
        combine(dst, Swizzle::X, Swizzle::Y)?;
        Ok(result)
    }

    /// Reads from a uniform block.
    fn load_uniform(
        &mut self,
        expr: &Expr,
        result: Src,
        dst: Dst,
        block: Src,
        mut offset: Src,
    ) -> Result<Src, Error> {
        let [known_block, known_offset] = expr.operands.as_slice() else {
            return Err(Error::Invalid(expr.op.name()));
        };
        let known_block = known_block.as_constant().map(|c| c.u32(0));
        let mut constant = known_offset.as_constant().map(|c| c.u32(0));
        let index = self.temporary(Type::UINT)?;
        let mut src = Src {
            index2: Some(known_block.map_or(1, |b| b.wrapping_add(1)) as i16),
            ..Src::new(File::Constant, 0, expr.ty.base)
        };
        if constant.is_none() {
            // A constant part of the offset goes into the index.
            if let Rvalue::Expr(sum) = known_offset
                && sum.op == Op::Add
                && let [variable, part] = sum.operands.as_slice()
                && let Some(part) = part.as_constant()
            {
                constant = Some(part.u32(0));
                offset = self.value(variable)?;
            }
            let four = self.int(4)?;
            self.emit(Opcode::Ushr, index.clone().into(), [offset, four])?;
            src.reladdr = Some(Box::new(index));
        }
        if known_block.is_none() {
            src.reladdr2 = Some(Box::new(block));
        }
        let constant = constant.unwrap_or(0);
        src.index = (constant / 16) as i32;
        let unit = if expr.ty.is_64bit() { 8 } else { 4 };
        let component = (constant % 16 / unit) as u8;
        src.swizzle = Swizzle::for_size(expr.ty.vector_elements.into()).shifted(component);
        if expr.ty.is_boolean() {
            let zero = self.int(0)?;
            self.emit(Opcode::Usne, dst, [src, zero])?;
        } else {
            self.emit(Opcode::Mov, dst, [src])?;
        }
        Ok(result)
    }

    /// Makes 64-bit numbers of 32-bit ones without a sign, two in each register.
    fn extend_to_64bit(&mut self, from_bool: bool, src: Src, count: u8) -> Result<Src, Error> {
        let mut result = None;
        for first in [0, 2] {
            if first > 0 && count <= first {
                break;
            }
            let temp = self.temporary(Type::UVEC4)?;
            let (low, high) = if count > first + 1 {
                (mask::X | mask::Z, mask::Y | mask::W)
            } else {
                (mask::X, mask::Y)
            };
            let dst = Dst::from(temp.clone());
            let zero = self.int(0)?;
            self.emit(Opcode::Mov, dst.clone().masked(high), [zero])?;
            let (x, y) = (
                src.swizzle.get(first.into()),
                src.swizzle.get(usize::from(first) + 1),
            );
            let words = src.clone().swizzled(Swizzle([x, x, y, y]));
            if from_bool {
                let one = self.int(1)?;
                self.emit(Opcode::And, dst.masked(low), [words, one])?;
            } else {
                self.emit(Opcode::Mov, dst.masked(low), [words])?;
            }
            result.get_or_insert(temp);
        }
        let result = result.ok_or(Error::Invalid("conversion"))?;
        Ok(result.with_ty(BaseType::Uint64))
    }

    /// Makes 32-bit numbers of 64-bit ones.
    fn low_words(&mut self, ty: BaseType, src: Src, count: u8) -> Result<Src, Error> {
        let temp = self.temporary(Type::UVEC4)?;
        let mut word = src.clone().with_ty(BaseType::Uint);
        for i in 0..count {
            let component = src.swizzle.get(i.into());
            word.swizzle = if component % 2 == 1 {
                Swizzle::Z
            } else {
                Swizzle::X
            };
            // The third number is read from the first register, like in the original.
            if component > 2 {
                word.index = src.index + 1;
            }
            let dst = Dst::from(temp.clone()).masked(1 << i);
            self.emit(Opcode::Mov, dst, [word.clone()])?;
        }
        Ok(temp.with_ty(ty))
    }
}

/// Writes as many components as the type has.
fn whole(result: &Src, ty: Type) -> Dst {
    Dst::from(result.clone()).masked((1u8 << ty.vector_elements.min(4)) - 1)
}
