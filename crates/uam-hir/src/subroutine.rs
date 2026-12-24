// SPDX-License-Identifier: MIT
// Copyright © 2015 Red Hat

//! Calls through subroutine uniforms.

use uam_ast::{Loc, State};
use uam_ir::build::{equal, subr_to_int};
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Call, FuncId, Inst, Ir, NodeId, Rvalue, SigId};

/// Gives each function that has no index the first one that is free.
pub(crate) fn assign_subroutine_indexes(ir: &mut Ir, subroutines: &[FuncId]) {
    let mut index = 0;
    for &function in subroutines {
        while ir[function].subroutine_index == -1 {
            if !subroutines
                .iter()
                .any(|&other| ir[other].subroutine_index == index)
            {
                ir[function].subroutine_index = index;
            }
            index += 1;
        }
    }
}

/// Replaces each call through a subroutine uniform by calls of all functions that it can stand
/// for, behind comparisons with their indices.
pub fn lower_subroutine(ir: &mut Ir, subroutines: &[FuncId], state: &mut State) {
    let body = ir.body;
    visit_list_mut(&mut Lower { subroutines, state }, ir, body);
}

struct Lower<'a> {
    subroutines: &'a [FuncId],
    state: &'a mut State,
}

/// The signature with exactly the types of the arguments.
fn find_signature(ir: &Ir, function: FuncId, args: &[Rvalue]) -> Option<SigId> {
    ir[function].signatures.iter().copied().find(|&sig| {
        let parameters = &ir[sig].parameters;
        parameters.len() == args.len()
            && parameters
                .iter()
                .zip(args)
                .all(|(&parameter, arg)| ir[parameter].ty == arg.ty())
    })
}

impl VisitorMut for Lower<'_> {
    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Call(call) = inst else {
            return Flow::Continue;
        };
        let Some((var, element)) = &call.sub_var else {
            return Flow::Continue;
        };
        let ty = ir[*var].ty.without_array();
        let mut last = None;
        for &function in self.subroutines.iter().rev() {
            if !ir[function].subroutine_types.contains(&ty) {
                continue;
            }
            let Some(callee) = find_signature(ir, function, &call.args) else {
                // The original crashes here.
                self.state.error(
                    Loc::default(),
                    format_args!(
                        "subroutine type mismatch '{}' - signatures do not match\n",
                        ty.name
                    ),
                );
                continue;
            };
            let uniform = match element {
                Some(element) => ir.copy_value(element),
                None => ir.deref(*var).into(),
            };
            let is_function = equal(subr_to_int(uniform), ir[function].subroutine_index);
            let then = ir.new_list();
            let args = call.args.iter().map(|arg| ir.copy_value(arg)).collect();
            let call = Call {
                callee,
                return_deref: call.return_deref.as_ref().map(|to| ir.copy_value(to)),
                args,
                sub_var: None,
            };
            ir.emit(then, Inst::Call(call));
            let otherwise = ir.new_list();
            if let Some(last) = last {
                ir.push_tail(otherwise, last);
            }
            last = Some(ir.new_node(Inst::If(is_function, then, otherwise)));
        }
        if let Some(last) = last {
            ir.insert_before(node, last);
        }
        ir.remove(node);
        Flow::Continue
    }

    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}
