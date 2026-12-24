// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Inst, Ir, NodeId, Rvalue};

/// Moves a jump behind an `if` that ends with it in both branches, and removes `continue` at the
/// end of a loop.
pub fn optimize_redundant_jumps(ir: &mut Ir) -> bool {
    let mut v = RedundantJumps { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct RedundantJumps {
    progress: bool,
}

impl VisitorMut for RedundantJumps {
    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match *inst {
            Inst::If(_, then, otherwise) => {
                if let (Some(a), Some(b)) = (ir.last(then), ir.last(otherwise))
                    && matches!(
                        (&ir[a], &ir[b]),
                        (Inst::Break, Inst::Break) | (Inst::Continue, Inst::Continue)
                    )
                {
                    ir.remove(a);
                    ir.remove(b);
                    ir.insert_after(node, a);
                    if ir.is_empty(then) && ir.is_empty(otherwise) {
                        ir.remove(node);
                    }
                    self.progress = true;
                }
            }
            Inst::Loop(body) => {
                if let Some(last) = ir.last(body)
                    && matches!(ir[last], Inst::Continue)
                {
                    ir.remove(last);
                    self.progress = true;
                }
            }
            _ => {}
        }
        Flow::Continue
    }
}
