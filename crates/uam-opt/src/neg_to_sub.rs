// SPDX-License-Identifier: MIT
// Copyright © 2016 Intel Corporation

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Ir, Op, Rvalue};

/// Makes a subtraction of `a + -b` and `-a + b`.
#[doc(alias = "add_neg_to_sub_visitor")]
pub fn add_neg_to_sub(ir: &mut Ir) {
    let body = ir.body;
    visit_list_mut(&mut AddNegToSub, ir, body);
}

struct AddNegToSub;

impl VisitorMut for AddNegToSub {
    fn leave_value(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        let Rvalue::Expr(e) = value else {
            return Flow::Continue;
        };
        let is_neg = |value: &Rvalue| matches!(value, Rvalue::Expr(e) if e.op == Op::Neg);
        if e.op == Op::Add
            && let Some(i) = e.operands.iter().position(is_neg)
            && let Rvalue::Expr(mut neg) = e.operands.remove(i)
        {
            e.op = Op::Sub;
            e.operands.push(neg.operands.remove(0));
        }
        Flow::Continue
    }
}
