// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Call, Inst, Ir, List, NodeId, Rvalue, generate_inline};

/// Puts the body of a function in the place of each call. Functions with a `return` that is not at
/// the end stay, see [`do_lower_jumps`](crate::do_lower_jumps).
pub fn do_function_inlining(ir: &mut Ir) -> bool {
    let mut v = Inline { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct Inline {
    progress: bool,
}

impl VisitorMut for Inline {
    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Call(call) = inst
            && can_inline(ir, call)
        {
            generate_inline(ir, node, call);
            ir.remove(node);
            self.progress = true;
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}

fn returns(ir: &Ir, list: List) -> usize {
    ir.iter(list)
        .map(|node| match ir[node] {
            Inst::Return(_) => 1,
            Inst::If(_, then, otherwise) => returns(ir, then) + returns(ir, otherwise),
            Inst::Loop(body) => returns(ir, body),
            _ => 0,
        })
        .sum()
}

fn can_inline(ir: &Ir, call: &Call) -> bool {
    let callee = &ir[call.callee];
    let ends_with_return = ir
        .last(callee.body)
        .is_some_and(|last| matches!(ir[last], Inst::Return(_)));
    callee.is_defined && returns(ir, callee.body) + usize::from(!ends_with_return) == 1
}
