// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

//! Short functions that make values. The type of the result follows from the operation. An
//! [`Emitter`] adds instructions.

use uam_types::{BaseType, Type};

use crate::{Assign, Deref, Inst, Ir, List, Mask, NodeId, Op, Rvalue, VarMode};

/// Where an [`Emitter`] puts instructions.
#[derive(Clone, Copy, Debug)]
pub enum To {
    Before(NodeId),
    End(List),
}

/// Adds instructions, each one behind the last.
#[doc(alias = "ir_factory")]
pub struct Emitter<'a> {
    pub ir: &'a mut Ir,
    pub to: To,
}

impl<'a> Emitter<'a> {
    pub fn before(ir: &'a mut Ir, node: NodeId) -> Self {
        Self {
            ir,
            to: To::Before(node),
        }
    }

    pub fn end(ir: &'a mut Ir, list: List) -> Self {
        Self {
            ir,
            to: To::End(list),
        }
    }

    pub fn emit(&mut self, inst: Inst) -> NodeId {
        let node = self.ir.new_node(inst);
        match self.to {
            To::Before(at) => self.ir.insert_before(at, node),
            To::End(list) => self.ir.push_tail(list, node),
        }
        node
    }

    /// Declares a new temporary.
    #[doc(alias = "make_temp")]
    pub fn temp(&mut self, ty: Type) -> Deref {
        let var = self.ir.new_var(ty, "", VarMode::Temporary);
        self.emit(Inst::Variable(var));
        self.ir.deref(var)
    }

    /// Declares a new temporary with a value.
    pub fn temp_with(&mut self, value: impl Into<Rvalue>) -> Deref {
        let value = value.into();
        let temp = self.temp(value.ty());
        self.emit(Inst::Assign(Assign::new(temp, value, None)));
        temp
    }

    /// Writes all rows of `lhs`.
    #[doc(alias = "assign")]
    pub fn set(&mut self, lhs: impl Into<Rvalue>, rhs: impl Into<Rvalue>) {
        let lhs = lhs.into();
        let mask = (1 << lhs.ty().vector_elements) - 1;
        self.set_masked(lhs, rhs, mask);
    }

    /// Writes the components of `lhs` that are in the mask. `rhs` has one component for each.
    #[doc(alias = "assign")]
    pub fn set_masked(&mut self, lhs: impl Into<Rvalue>, rhs: impl Into<Rvalue>, mask: u32) {
        self.emit(Inst::Assign(Assign::with_mask(lhs, rhs, None, mask)));
    }
}

fn numeric(base: BaseType, ty: Type) -> Type {
    Type::instance(base, ty.vector_elements.into(), 1, 0, false)
}

/// The type of an operation with one operand.
fn unary_type(op: Op, ty: Type) -> Type {
    use Op::*;
    match op {
        F2i | B2i | U2i | D2i | BitcastF2i | BitCount | FindMsb | FindLsb | SubroutineToInt
        | I642i | U642i | FrexpExp => numeric(BaseType::Int, ty),
        B2f | I2f | U2f | D2f | BitcastI2f | BitcastU2f | I642f | U642f => {
            numeric(BaseType::Float, ty)
        }
        F2b | I2b | D2b | I642b => numeric(BaseType::Bool, ty),
        F2d | I2d | U2d | I642d | U642d | BitcastI642d | BitcastU642d => {
            numeric(BaseType::Double, ty)
        }
        I2u | F2u | D2u | BitcastF2u | I642u | U642u => numeric(BaseType::Uint, ty),
        I2i64 | U2i64 | B2i64 | F2i64 | D2i64 | U642i64 | BitcastD2i64 => {
            numeric(BaseType::Int64, ty)
        }
        I2u64 | U2u64 | F2u64 | D2u64 | I642u64 | BitcastD2u64 => numeric(BaseType::Uint64, ty),
        Noise => Type::FLOAT,
        UnpackDouble2x32 | UnpackUint2x32 | UnpackSampler2x32 | UnpackImage2x32 => Type::UVEC2,
        UnpackInt2x32 => Type::IVEC2,
        PackSnorm2x16 | PackSnorm4x8 | PackUnorm2x16 | PackUnorm4x8 | PackHalf2x16 => Type::UINT,
        PackDouble2x32 => Type::DOUBLE,
        PackInt2x32 => Type::INT64_T,
        PackUint2x32 => Type::UINT64_T,
        UnpackSnorm2x16 | UnpackUnorm2x16 | UnpackHalf2x16 => Type::VEC2,
        UnpackSnorm4x8 | UnpackUnorm4x8 => Type::VEC4,
        GetBufferSize | SsboUnsizedArrayLength => Type::INT,
        _ => ty,
    }
}

/// The type of an operation with two operands.
fn binary_type(op: Op, a: Type, b: Type) -> Type {
    use Op::*;
    match op {
        AllEqual | AnyNequal => Type::BOOL,
        Add | Sub | Min | Max | Pow | Mul | Div | Mod | LogicAnd | LogicXor | LogicOr | BitAnd
        | BitXor | BitOr => {
            if a.is_scalar() {
                b
            } else if !b.is_scalar() && op == Mul {
                Type::mul_type(a, b)
            } else {
                a
            }
        }
        Equal | Nequal | Gequal | Less => numeric(BaseType::Bool, a),
        Dot => a.base_type(),
        VectorExtract => a.scalar_type(),
        ImulHigh | Carry | Borrow | Lshift | Rshift | Ldexp | InterpolateAtOffset
        | InterpolateAtSample => a,
        _ => Type::FLOAT,
    }
}

pub fn unop(op: Op, a: impl Into<Rvalue>) -> Rvalue {
    let a = a.into();
    Rvalue::expr(op, unary_type(op, a.ty()), vec![a])
}

pub fn binop(op: Op, a: impl Into<Rvalue>, b: impl Into<Rvalue>) -> Rvalue {
    let (a, b) = (a.into(), b.into());
    Rvalue::expr(op, binary_type(op, a.ty(), b.ty()), vec![a, b])
}

pub fn triop(op: Op, a: impl Into<Rvalue>, b: impl Into<Rvalue>, c: impl Into<Rvalue>) -> Rvalue {
    let (a, b, c) = (a.into(), b.into(), c.into());
    let ty = if op == Op::Csel { b.ty() } else { a.ty() };
    Rvalue::expr(op, ty, vec![a, b, c])
}

pub fn bitfield_insert(
    a: impl Into<Rvalue>,
    b: impl Into<Rvalue>,
    offset: impl Into<Rvalue>,
    bits: impl Into<Rvalue>,
) -> Rvalue {
    let a = a.into();
    Rvalue::expr(
        Op::BitfieldInsert,
        a.ty(),
        vec![a, b.into(), offset.into(), bits.into()],
    )
}

/// The product of scalars or the dot product of vectors.
pub fn dot(a: impl Into<Rvalue>, b: impl Into<Rvalue>) -> Rvalue {
    let a = a.into();
    let op = if a.ty().vector_elements == 1 {
        Op::Mul
    } else {
        Op::Dot
    };
    binop(op, a, b)
}

pub fn clamp(a: impl Into<Rvalue>, low: impl Into<Rvalue>, high: impl Into<Rvalue>) -> Rvalue {
    min2(max2(a, low), high)
}

pub fn greater(a: impl Into<Rvalue>, b: impl Into<Rvalue>) -> Rvalue {
    binop(Op::Less, b, a)
}

pub fn lequal(a: impl Into<Rvalue>, b: impl Into<Rvalue>) -> Rvalue {
    binop(Op::Gequal, b, a)
}

/// The first components of a vector. A vector that has fewer keeps its size.
pub fn swizzle_for_size(a: impl Into<Rvalue>, components: u32) -> Rvalue {
    let a = a.into();
    let count = components.min(a.ty().vector_elements.into());
    Rvalue::masked(a, Mask::new([0, 1, 2, 3], count))
}

macro_rules! operations {
    (unary: $($un:ident $un_op:ident),*; binary: $($bin:ident $bin_op:ident),*; ternary: $($tri:ident $tri_op:ident),*) => {
        $(pub fn $un(a: impl Into<Rvalue>) -> Rvalue {
            unop(Op::$un_op, a)
        })*
        $(pub fn $bin(a: impl Into<Rvalue>, b: impl Into<Rvalue>) -> Rvalue {
            binop(Op::$bin_op, a, b)
        })*
        $(pub fn $tri(a: impl Into<Rvalue>, b: impl Into<Rvalue>, c: impl Into<Rvalue>) -> Rvalue {
            triop(Op::$tri_op, a, b, c)
        })*
    };
}

operations! {
    unary: trunc Trunc, round_even RoundEven, fract Fract, saturate Saturate, abs Abs, neg Neg,
        sin Sin, cos Cos, exp Exp, rcp Rcp, rsq Rsq, sqrt Sqrt, log Log, sign Sign,
        subr_to_int SubroutineToInt, logic_not LogicNot, bit_not BitNot, f2i F2i,
        bitcast_f2i BitcastF2i, i2f I2f, bitcast_i2f BitcastI2f, f2u F2u, bitcast_f2u BitcastF2u,
        u2f U2f, bitcast_u2f BitcastU2f, i2u I2u, u2i U2i, b2i B2i, i2b I2b, f2b F2b, b2f B2f,
        f2d F2d, i2d I2d, u2d U2d, bitcast_d2i64 BitcastD2i64, bitcast_d2u64 BitcastD2u64,
        bitcast_i642d BitcastI642d, bitcast_u642d BitcastU642d,
        interpolate_at_centroid InterpolateAtCentroid;
    binary: add Add, sub Sub, mul Mul, imul_high ImulHigh, div Div, carry Carry, borrow Borrow,
        equal Equal, nequal Nequal, less Less, gequal Gequal, logic_and LogicAnd, logic_or LogicOr,
        bit_or BitOr, bit_and BitAnd, bit_xor BitXor, lshift Lshift, rshift Rshift, min2 Min,
        max2 Max, interpolate_at_offset InterpolateAtOffset,
        interpolate_at_sample InterpolateAtSample;
    ternary: fma Fma, lrp Lrp, csel Csel, bitfield_extract BitfieldExtract
}

macro_rules! swizzles {
    ($($name:ident $components:expr, $count:literal;)*) => {
        $(pub fn $name(a: impl Into<Rvalue>) -> Rvalue {
            Rvalue::swizzle(a, $components, $count)
        })*
    };
}

swizzles! {
    swizzle_xxxx [0; 4], 4;
    swizzle_yyyy [1; 4], 4;
    swizzle_zzzz [2; 4], 4;
    swizzle_wwww [3; 4], 4;
    swizzle_x [0; 4], 1;
    swizzle_y [1; 4], 1;
    swizzle_z [2; 4], 1;
    swizzle_w [3; 4], 1;
    swizzle_xy [0, 1, 2, 3], 2;
    swizzle_xyz [0, 1, 2, 3], 3;
    swizzle_xyzw [0, 1, 2, 3], 4;
}
