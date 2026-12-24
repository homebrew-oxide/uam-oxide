// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::Emitter;
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Call, CloneMap, Inst, Ir, List, NodeId, Rvalue, VarId, VarMode};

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

/// Adds the body of the function in front of the call.
fn generate_inline(ir: &mut Ir, node: NodeId, call: &mut Call) {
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
    if let Some(last) = ir.last(body)
        && let Inst::Return(value) = &mut ir[last]
    {
        let value = value.take();
        ir.remove(last);
        if let (Some(value), Some(result)) = (value, &call.return_deref) {
            let result = ir.copy_value(result);
            ir.emit(body, Inst::Assign(Assign::new(result, value, None)));
        }
    }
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
