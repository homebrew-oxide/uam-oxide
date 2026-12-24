// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::{Emitter, binop, logic_not, unop};
use uam_ir::visit::{At, Flow, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Constant, Inst, Ir, NodeId, Op, Rvalue};
use uam_types::Type;

/// Replaces operations with matrices by operations with their columns.
pub fn do_mat_op_to_vec(ir: &mut Ir) -> bool {
    let body = ir.body;
    visit_list_mut(&mut Flatten, ir, body);
    let mut v = MatrixToVector { progress: false };
    visit_list_mut(&mut v, ir, body);
    v.progress
}

fn has_matrix_operand(value: &Rvalue) -> bool {
    value
        .as_expr()
        .is_some_and(|e| e.operands.iter().any(|o| o.ty().is_matrix()))
}

/// Gives each operation with a matrix its own assignment to a temporary.
#[doc(alias = "do_expression_flattening")]
struct Flatten;

impl VisitorMut for Flatten {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if has_matrix_operand(value) {
            let operation = std::mem::replace(value, Rvalue::Error);
            *value = Emitter::before(ir, at.node).temp_with(operation).into();
        }
    }
}

struct MatrixToVector {
    progress: bool,
}

/// A column, or a copy of something that is no matrix.
fn column(ir: &Ir, value: &Rvalue, i: u32) -> Rvalue {
    let copy = ir.copy_value(value);
    if copy.ty().is_matrix() {
        Rvalue::index(copy, i as i32)
    } else {
        copy
    }
}

fn component(value: Rvalue, i: u32) -> Rvalue {
    Rvalue::swizzle(value, [i as u8, 0, 0, 0], 1)
}

/// The sum of the columns of a matrix, each multiplied with a component of a vector.
fn mul_mat_vec(ir: &Ir, a: &Rvalue, b: &Rvalue, b_column: u32) -> Rvalue {
    let product = |i| {
        binop(
            Op::Mul,
            column(ir, a, i),
            component(column(ir, b, b_column), i),
        )
    };
    let columns = u32::from(a.ty().matrix_columns);
    (1..columns).fold(product(0), |sum, i| binop(Op::Add, sum, product(i)))
}

impl MatrixToVector {
    /// Emits the operation for each column. `false` if there is no way to do that.
    fn lower(to: &mut Emitter<'_>, op: Op, result: &Rvalue, operands: &[Rvalue]) -> bool {
        let matrix = operands.iter().find(|o| o.ty().is_matrix());
        let columns = matrix.map_or(1, |m| m.ty().matrix_columns.into());
        let set = |to: &mut Emitter<'_>, lhs: Rvalue, rhs: Rvalue| {
            to.emit(Inst::Assign(Assign::new(lhs, rhs, None)));
        };
        match (op, operands) {
            (Op::D2f | Op::F2d | Op::Neg, [a]) => {
                for i in 0..columns {
                    let value = unop(op, column(to.ir, a, i));
                    set(to, column(to.ir, result, i), value);
                }
            }
            (Op::Add | Op::Sub | Op::Div | Op::Mod, [a, b]) => {
                for i in 0..columns {
                    let value = binop(op, column(to.ir, a, i), column(to.ir, b, i));
                    set(to, column(to.ir, result, i), value);
                }
            }
            (Op::Mul, [a, b]) if a.ty().is_scalar() || b.ty().is_scalar() => {
                let (matrix, scalar) = if a.ty().is_scalar() { (b, a) } else { (a, b) };
                for i in 0..columns {
                    let value = binop(op, column(to.ir, matrix, i), to.ir.copy_value(scalar));
                    set(to, column(to.ir, result, i), value);
                }
            }
            (Op::Mul, [a, b]) if a.ty().is_matrix() => {
                for i in 0..b.ty().matrix_columns.into() {
                    let value = mul_mat_vec(to.ir, a, b, i);
                    set(to, column(to.ir, result, i), value);
                }
            }
            (Op::Mul, [a, b]) => {
                for i in 0..columns {
                    let value = binop(Op::Dot, to.ir.copy_value(a), column(to.ir, b, i));
                    set(to, component(to.ir.copy_value(result), i), value);
                }
            }
            (Op::AllEqual | Op::AnyNequal, [a, b]) => {
                let differs = to.temp(Type::bvec(columns));
                for i in 0..columns {
                    let value = binop(Op::AnyNequal, column(to.ir, b, i), column(to.ir, a, i));
                    to.set_masked(differs, value, 1 << i);
                }
                let mut any = binop(Op::AnyNequal, differs, Constant::bools(false, columns));
                if op == Op::AllEqual {
                    any = logic_not(any);
                }
                set(to, to.ir.copy_value(result), any);
            }
            _ => return false,
        }
        true
    }
}

impl VisitorMut for MatrixToVector {
    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            return Flow::Continue;
        };
        if !has_matrix_operand(&assign.rhs) {
            return Flow::Continue;
        }
        let Rvalue::Expr(e) = &mut assign.rhs else {
            return Flow::Continue;
        };
        let result = assign.lhs.variable_referenced();
        let mut to = Emitter::before(ir, node);
        // Operands are used several times, and the result is written in several steps.
        for operand in &mut e.operands {
            if !operand.is_dereference() || operand.variable_referenced() == result {
                let value = std::mem::replace(operand, Rvalue::Error);
                *operand = to.temp_with(value).into();
            }
        }
        if Self::lower(&mut to, e.op, &assign.lhs, &e.operands) {
            ir.remove(node);
            self.progress = true;
        }
        Flow::Continue
    }
}
