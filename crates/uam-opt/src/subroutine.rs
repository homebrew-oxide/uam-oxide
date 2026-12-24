// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::{equal, subr_to_int};
use uam_ir::visit::{Flow, VisitorMut, visit_list_mut};
use uam_ir::{Call, FuncId, Inst, Ir, NodeId, Rvalue, VarId};

/// Replaces a call through a subroutine uniform by a branch for each function that it can stand
/// for. `subroutines` are the functions that have subroutine types.
pub fn lower_subroutine(ir: &mut Ir, subroutines: &[FuncId]) {
    let body = ir.body;
    visit_list_mut(&mut LowerSubroutine { subroutines }, ir, body);
}

struct LowerSubroutine<'a> {
    subroutines: &'a [FuncId],
}

impl VisitorMut for LowerSubroutine<'_> {
    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Call(call) = inst else {
            return Flow::Continue;
        };
        let Some((uniform, index)) = &call.sub_var else {
            return Flow::Continue;
        };
        let ty = ir[*uniform].ty.without_array();
        let mut branches = None;
        for &function in self.subroutines.iter().rev() {
            let function = &ir[function];
            if !function.subroutine_types.contains(&ty) {
                continue;
            }
            let number = function.subroutine_index;
            let takes_args = |parameters: &[VarId]| {
                parameters.len() == call.args.len()
                    && parameters
                        .iter()
                        .zip(&call.args)
                        .all(|(&parameter, arg)| ir[parameter].ty == arg.ty())
            };
            let mut signatures = function.signatures.iter().copied();
            let Some(callee) = signatures.find(|&sig| takes_args(&ir[sig].parameters)) else {
                continue;
            };
            let selected: Rvalue = match index {
                Some(index) => ir.copy_value(index),
                None => ir.deref(*uniform).into(),
            };
            let direct = Call {
                callee,
                return_deref: call.return_deref.as_ref().map(|d| ir.copy_value(d)),
                args: call.args.iter().map(|arg| ir.copy_value(arg)).collect(),
                sub_var: None,
            };
            let (then, otherwise) = (ir.new_list(), ir.new_list());
            ir.emit(then, Inst::Call(direct));
            if let Some(others) = branches {
                ir.push_tail(otherwise, others);
            }
            let condition = equal(subr_to_int(selected), number);
            branches = Some(ir.new_node(Inst::If(condition, then, otherwise)));
        }
        if let Some(branches) = branches {
            ir.insert_before(node, branches);
        }
        ir.remove(node);
        Flow::Continue
    }
}
