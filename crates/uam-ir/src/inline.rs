// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use crate::build::Emitter;
use crate::visit::{At, Flow, VisitorMut, visit_list_mut};
use crate::{Assign, Call, CloneMap, Inst, Ir, List, NodeId, Rvalue, VarId, VarMode};

/// Reads the indices in something that is written, so that they are not read again after the call.
fn save_indices(to: &mut Emitter<'_>, value: &mut Rvalue) {
    match value {
        Rvalue::Index(i) => {
            if i.index.as_constant().is_none() {
                let index = std::mem::replace(&mut *i.index, Rvalue::Error);
                *i.index = to.temp_with(index).into();
            }
            save_indices(to, &mut i.array);
        }
        Rvalue::Field(f) => save_indices(to, &mut f.record),
        Rvalue::Swizzle(s) => save_indices(to, &mut s.value),
        _ => {}
    }
}

/// Lets each `return` with a value write the result. One without a value is the last instruction, so
/// nothing takes its place.
#[doc(alias = "replace_return_with_assignment")]
fn replace_returns(ir: &mut Ir, list: List, result: Option<&Rvalue>) {
    for node in ir.nodes(list) {
        match &mut ir[node] {
            Inst::Return(value) => {
                if let (Some(value), Some(result)) = (value.take(), result) {
                    let assign = Assign::new(ir.copy_value(result), value, None);
                    let assign = ir.new_node(Inst::Assign(assign));
                    ir.insert_before(node, assign);
                }
                ir.remove(node);
            }
            &mut Inst::If(_, then, otherwise) => {
                replace_returns(ir, then, result);
                replace_returns(ir, otherwise, result);
            }
            &mut Inst::Loop(body) => replace_returns(ir, body, result),
            _ => {}
        }
    }
}

/// Adds the body of the function in front of the call, which stands in `node`. No instruction of the
/// function may run behind a `return`.
pub fn generate_inline(ir: &mut Ir, node: NodeId, call: &mut Call) {
    let parameters = ir[call.callee].parameters.clone();
    let mut map = CloneMap::default();
    let mut to = Emitter::before(ir, node);
    // Samplers and images cannot be copied. The body uses the argument itself.
    let mut replaced = Vec::new();
    let mut results = Vec::new();
    for (&parameter, mut arg) in parameters.iter().zip(std::mem::take(&mut call.args)) {
        let mode = to.ir[parameter].data.mode;
        if to.ir[parameter].ty.contains_opaque()
            && arg.is_dereference()
            && mode == VarMode::FunctionIn
        {
            replaced.push((parameter, arg));
            continue;
        }
        let copy = to.ir.clone_var(parameter, &mut map);
        to.ir[copy].data.mode = VarMode::Temporary;
        to.ir[copy].data.read_only = false;
        to.emit(Inst::Variable(copy));
        let copy = to.ir.deref(copy);
        if matches!(mode, VarMode::FunctionIn | VarMode::ConstIn) {
            to.emit(Inst::Assign(Assign::new(copy, arg, None)));
            continue;
        }
        save_indices(&mut to, &mut arg);
        if mode == VarMode::FunctionInout {
            let value = to.ir.copy_value(&arg);
            to.emit(Inst::Assign(Assign::new(copy, value, None)));
        }
        results.push((arg, copy));
    }

    let body = ir.clone_statements(ir[call.callee].body, &mut map);
    replace_returns(ir, body, call.return_deref.as_ref());
    for (parameter, arg) in replaced {
        visit_list_mut(&mut ReplaceVariable { parameter, arg }, ir, body);
    }
    ir.insert_list_before(node, body);
    let mut to = Emitter::before(ir, node);
    for (arg, copy) in results {
        to.emit(Inst::Assign(Assign::new(arg, copy, None)));
    }
}

#[doc(alias = "do_variable_replacement")]
struct ReplaceVariable {
    parameter: VarId,
    arg: Rvalue,
}

impl VisitorMut for ReplaceVariable {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        if value.as_var() != Some(self.parameter) {
            return Flow::Continue;
        }
        *value = ir.copy_value(&self.arg);
        Flow::Skip
    }
}
