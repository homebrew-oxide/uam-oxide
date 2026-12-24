// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

use uam_ir::build::Emitter;
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};
use uam_types::Type;

/// Ends loops once the pixel is discarded, since a discarded pixel goes on to run for the
/// derivatives of the other ones and may never get to the end of the loop.
pub fn lower_discard_flow(ir: &mut Ir) {
    let discarded = ir.new_var(Type::BOOL, "discarded", VarMode::Temporary);
    let declaration = ir.new_node(Inst::Variable(discarded));
    let body = ir.body;
    ir.push_head(body, declaration);
    visit_list_mut(&mut DiscardFlow { discarded }, ir, body);
}

struct DiscardFlow {
    discarded: VarId,
}

impl DiscardFlow {
    #[doc(alias = "generate_discard_break")]
    fn break_if_discarded(&self, ir: &mut Ir) -> NodeId {
        let (then, otherwise) = (ir.new_list(), ir.new_list());
        ir.emit(then, Inst::Break);
        ir.new_node(Inst::If(ir.deref(self.discarded).into(), then, otherwise))
    }
}

impl VisitorMut for DiscardFlow {
    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Continue => {
                let exit = self.break_if_discarded(ir);
                ir.insert_before(node, exit);
            }
            Inst::Discard(condition) => {
                let discarded = ir.deref(self.discarded);
                let value = match condition {
                    Some(condition) => std::mem::replace(condition, discarded.into()),
                    None => true.into(),
                };
                let assign = Assign::new(discarded, value, None);
                Emitter::before(ir, node).emit(Inst::Assign(assign));
            }
            Inst::Loop(body) => {
                let exit = self.break_if_discarded(ir);
                ir.push_tail(*body, exit);
            }
            _ => {}
        }
        Flow::Continue
    }

    fn enter_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        if ir.function_name(sig) == "main" {
            let assign = Assign::new(ir.deref(self.discarded), false, None);
            let assign = ir.new_node(Inst::Assign(assign));
            ir.push_head(ir[sig].body, assign);
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}
