// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Conversions and the types that operators give.

use uam_ast::{Loc, Op as AstOp, State};
use uam_ir::build::unop;
use uam_ir::{Ir, Op, Rvalue};
use uam_types::{BaseType, Type};

use crate::Hir;
use crate::expr::symbol;

/// The operation for a conversion that the language does without being asked.
#[doc(alias = "get_implicit_conversion_operation")]
fn implicit_conversion(to: BaseType, from: BaseType, state: &State) -> Option<Op> {
    use BaseType::*;
    Some(match (to, from) {
        (Float, Int) => Op::I2f,
        (Float, Uint) => Op::U2f,
        (Uint, Int) if state.has_implicit_uint_to_int_conversion() => Op::I2u,
        (Double, _) if state.has_double() => match from {
            Int => Op::I2d,
            Uint => Op::U2d,
            Float => Op::F2d,
            Int64 => Op::I642d,
            Uint64 => Op::U642d,
            _ => return None,
        },
        (Uint64, _) if state.has_int64() => match from {
            Int => Op::I2u64,
            Uint => Op::U2u64,
            Int64 => Op::I642u64,
            _ => return None,
        },
        (Int64, Int) if state.has_int64() => Op::I2i64,
        _ => return None,
    })
}

/// Converts a value, without looking at whether the language allows it. A value that has another
/// base type afterwards has no conversion.
pub(crate) fn convert_component(ir: &Ir, value: Rvalue, desired: Type) -> Rvalue {
    use BaseType::*;
    let ty = value.ty();
    if ty.is_error() || ty.base == desired.base {
        return value;
    }
    let result = match (desired.base, ty.base) {
        (Uint, Int) => unop(Op::I2u, value),
        (Uint, Float) => unop(Op::F2u, value),
        (Uint, Bool) => unop(Op::I2u, unop(Op::B2i, value)),
        (Uint, Double) => unop(Op::D2u, value),
        (Uint, Uint64) => unop(Op::U642u, value),
        (Uint, Int64) => unop(Op::I642u, value),
        (Uint, Sampler) => unop(Op::UnpackSampler2x32, value),
        (Uint, Image) => unop(Op::UnpackImage2x32, value),
        (Int, Uint) => unop(Op::U2i, value),
        (Int, Float) => unop(Op::F2i, value),
        (Int, Bool) => unop(Op::B2i, value),
        (Int, Double) => unop(Op::D2i, value),
        (Int, Uint64) => unop(Op::U642i, value),
        (Int, Int64) => unop(Op::I642i, value),
        (Bool, Uint) => unop(Op::I2b, unop(Op::U2i, value)),
        (Bool, Uint64) => unop(Op::I642b, unop(Op::U642i64, value)),
        (Double, Int) => unop(Op::I2d, value),
        (Double, Uint) => unop(Op::U2d, value),
        (Double, Bool) => unop(Op::F2d, unop(Op::B2f, value)),
        (Uint64, Int) => unop(Op::I2u64, value),
        (Uint64, Uint) => unop(Op::U2u64, value),
        (Uint64, Bool) => unop(Op::I642u64, unop(Op::B2i64, value)),
        (Uint64, Float) => unop(Op::F2u64, value),
        (Uint64, Double) => unop(Op::D2u64, value),
        (Uint64, Int64) => unop(Op::I642u64, value),
        (Int64, Int) => unop(Op::I2i64, value),
        (Int64, Uint) => unop(Op::U2i64, value),
        (Int64, Bool) => unop(Op::B2i64, value),
        (Int64, Float) => unop(Op::F2i64, value),
        (Int64, Double) => unop(Op::D2i64, value),
        (Int64, Uint64) => unop(Op::U642i64, value),
        // These can be matrices, or handles, so the type does not follow from the operation.
        (to, from) => {
            let op = match (to, from) {
                (Float, Uint) => Op::U2f,
                (Float, Int) => Op::I2f,
                (Float, Bool) => Op::B2f,
                (Float, Double) => Op::D2f,
                (Float, Uint64) => Op::U642f,
                (Float, Int64) => Op::I642f,
                (Bool, Int) => Op::I2b,
                (Bool, Float) => Op::F2b,
                (Bool, Double) => Op::D2b,
                (Bool, Int64) => Op::I642b,
                (Double, Float) => Op::F2d,
                (Double, Uint64) => Op::U642d,
                (Double, Int64) => Op::I642d,
                (Sampler, Uint) => Op::PackSampler2x32,
                (Image, Uint) => Op::PackImage2x32,
                _ => return value,
            };
            Rvalue::expr(op, desired, vec![value])
        }
    };
    fold(ir, result)
}

/// The constant that a value has, or the value itself.
pub(crate) fn fold(ir: &Ir, value: Rvalue) -> Rvalue {
    // Each level of a nested initializer comes here, copies of the inner ones would add up.
    if matches!(value, Rvalue::Constant(_)) {
        return value;
    }
    value.evaluate(ir).map_or(value, Rvalue::from)
}

impl Hir<'_> {
    /// Makes the base type of `from` the same as the one of `to` if the language allows that.
    #[doc(alias = "apply_implicit_conversion")]
    pub(crate) fn convert_implicitly(&self, to: Type, from: &mut Rvalue) -> bool {
        let ty = from.ty();
        if to.base == ty.base {
            return true;
        }
        if !self.state.has_implicit_conversions() || !to.is_numeric() || !ty.is_numeric() {
            return false;
        }
        let Some(op) = implicit_conversion(to.base, ty.base, self.state) else {
            return false;
        };
        let to = Type::numeric(to.base, ty.vector_elements.into(), ty.matrix_columns.into());
        let value = std::mem::replace(from, Rvalue::Error);
        *from = Rvalue::expr(op, to, vec![value]);
        true
    }

    /// Converts one of two operands to the type of the other one.
    pub(crate) fn convert_either(&self, a: &mut Rvalue, b: &mut Rvalue) -> bool {
        self.convert_implicitly(a.ty(), b) || self.convert_implicitly(b.ty(), a)
    }

    pub(crate) fn arithmetic_result_type(
        &mut self,
        a: &mut Rvalue,
        b: &mut Rvalue,
        multiply: bool,
        loc: Loc,
    ) -> Type {
        if !a.ty().is_numeric() || !b.ty().is_numeric() {
            return self.type_error(loc, "operands to arithmetic operators must be numeric");
        }
        if !self.convert_either(a, b) {
            return self.type_error(
                loc,
                "could not implicitly convert operands to arithmetic operator",
            );
        }
        let (a, b) = (a.ty(), b.ty());
        if a.base != b.base {
            return self.type_error(loc, "base type mismatch for arithmetic operator");
        }
        if a.is_scalar() {
            return b;
        }
        if b.is_scalar() {
            return a;
        }
        if a.is_vector() && b.is_vector() {
            if a == b {
                return a;
            }
            return self.type_error(loc, "vector size mismatch for arithmetic operator");
        }
        if multiply {
            let ty = Type::mul_type(a, b);
            if ty.is_error() {
                self.error(loc, "size mismatch for matrix multiplication");
            }
            return ty;
        }
        if a == b {
            return a;
        }
        self.type_error(loc, "type mismatch")
    }

    fn type_error(&mut self, loc: Loc, message: impl std::fmt::Display) -> Type {
        self.error(loc, message);
        Type::ERROR
    }

    #[doc(alias = "unary_arithmetic_result_type")]
    pub(crate) fn unary_result_type(&mut self, ty: Type, loc: Loc) -> Type {
        if ty.is_numeric() {
            return ty;
        }
        self.type_error(loc, "operands to arithmetic operators must be numeric")
    }

    pub(crate) fn bit_logic_result_type(
        &mut self,
        a: &mut Rvalue,
        b: &mut Rvalue,
        op: AstOp,
        loc: Loc,
    ) -> Type {
        let op = symbol(op);
        if !self.state.check_bitwise_operations_allowed(loc) {
            return Type::ERROR;
        }
        for (value, side) in [(&*a, "LHS"), (&*b, "RHS")] {
            if !value.ty().is_integer_32_64() {
                return self.type_error(loc, format_args!("{side} of `{op}' must be an integer"));
            }
        }
        if a.ty().base != b.ty().base {
            if !self.convert_either(a, b) {
                return self.type_error(
                    loc,
                    format_args!("could not implicitly convert operands to `{op}` operator"),
                );
            }
            self.warning(
                loc,
                format_args!(
                    "some implementations may not support implicit int -> uint conversions for \
                     `{op}' operators; consider casting explicitly for portability"
                ),
            );
        }
        let (a, b) = (a.ty(), b.ty());
        if a.base != b.base {
            return self.type_error(
                loc,
                format_args!("operands of `{op}' must have the same base type"),
            );
        }
        if a.is_vector() && b.is_vector() && a.vector_elements != b.vector_elements {
            return self.type_error(
                loc,
                format_args!("operands of `{op}' cannot be vectors of different sizes"),
            );
        }
        if a.is_scalar() { b } else { a }
    }

    pub(crate) fn modulus_result_type(&mut self, a: &mut Rvalue, b: &mut Rvalue, loc: Loc) -> Type {
        if !self
            .state
            .check_version(130, 300, loc, "operator '%' is reserved")
        {
            return Type::ERROR;
        }
        for (value, side) in [(&*a, "LHS"), (&*b, "RHS")] {
            if !value.ty().is_integer_32_64() {
                return self
                    .type_error(loc, format_args!("{side} of operator % must be an integer"));
            }
        }
        if !self.convert_either(a, b) {
            return self.type_error(
                loc,
                "could not implicitly convert operands to modulus (%) operator",
            );
        }
        let (a, b) = (a.ty(), b.ty());
        if !a.is_vector() {
            return b;
        }
        if !b.is_vector() || a.vector_elements == b.vector_elements {
            return a;
        }
        self.type_error(loc, "type mismatch")
    }

    pub(crate) fn relational_result_type(
        &mut self,
        a: &mut Rvalue,
        b: &mut Rvalue,
        loc: Loc,
    ) -> Type {
        let fits = |value: &Rvalue| value.ty().is_numeric() && value.ty().is_scalar();
        if !fits(a) || !fits(b) {
            return self.type_error(
                loc,
                "operands to relational operators must be scalar and numeric",
            );
        }
        if !self.convert_either(a, b) {
            return self.type_error(
                loc,
                "could not implicitly convert operands to relational operator",
            );
        }
        if a.ty().base != b.ty().base {
            return self.type_error(loc, "base type mismatch");
        }
        Type::BOOL
    }

    pub(crate) fn shift_result_type(&mut self, a: Type, b: Type, op: AstOp, loc: Loc) -> Type {
        let op = symbol(op);
        if !self.state.check_bitwise_operations_allowed(loc) {
            return Type::ERROR;
        }
        for (fits, side) in [(a.is_integer_32_64(), "LHS"), (b.is_integer(), "RHS")] {
            if !fits {
                return self.type_error(
                    loc,
                    format_args!("{side} of operator {op} must be an integer or integer vector"),
                );
            }
        }
        if a.is_scalar() && !b.is_scalar() {
            return self.type_error(
                loc,
                format_args!(
                    "if the first operand of {op} is scalar, the second must be scalar as well"
                ),
            );
        }
        if a.is_vector() && b.is_vector() && a.vector_elements != b.vector_elements {
            return self.type_error(
                loc,
                format_args!("vector operands to operator {op} must have same number of elements"),
            );
        }
        a
    }
}
