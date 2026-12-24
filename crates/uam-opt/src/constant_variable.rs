// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Constant, Inst, Ir, List, NodeId, Rvalue, VarId, VarMode};

use crate::dead_code::signatures;

/// Finds variables that are written once, with a constant. Reading them gives the constant then.
pub fn do_constant_variable(ir: &mut Ir) -> bool {
    constant_variable(ir, ir.body)
}

/// Like [`do_constant_variable`] for the variables in each function.
pub fn do_constant_variable_unlinked(ir: &mut Ir) -> bool {
    signatures(ir).into_iter().fold(false, |progress, sig| {
        constant_variable(ir, ir[sig].body) | progress
    })
}

fn constant_variable(ir: &mut Ir, list: List) -> bool {
    let mut assignments = Assignments::default();
    visit_list(&mut assignments, ir, list);
    let mut progress = false;
    for (var, writes) in assignments.0 {
        if writes.count == 1
            && writes.declared
            && let Some(value) = writes.value
        {
            ir[var].constant_value = Some(value);
            progress = true;
        }
    }
    progress
}

#[derive(Default)]
struct Writes {
    count: u32,
    /// The value of the first assignment if it is known.
    value: Option<Constant>,
    declared: bool,
}

#[derive(Default)]
struct Assignments(HashMap<VarId, Writes>);

impl Visitor for Assignments {
    fn variable(&mut self, _: &Ir, var: VarId) -> Flow {
        self.0.entry(var).or_default().declared = true;
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match &ir[node] {
            Inst::Assign(assign) => {
                let Some(var) = assign.lhs.variable_referenced() else {
                    return Flow::Skip;
                };
                let writes = self.0.entry(var).or_default();
                writes.count += 1;
                if writes.count == 1
                    && ir[var].constant_value.is_none()
                    && assign.condition.is_none()
                    && assign.whole_variable_written(ir).is_some()
                    && !matches!(
                        ir[var].data.mode,
                        VarMode::ShaderStorage | VarMode::ShaderShared
                    )
                {
                    writes.value = assign.rhs.evaluate(ir);
                }
            }
            Inst::Call(call) => {
                let written = ir[call.callee]
                    .parameters
                    .iter()
                    .zip(&call.args)
                    .filter(|(parameter, _)| {
                        matches!(
                            ir[**parameter].data.mode,
                            VarMode::FunctionOut | VarMode::FunctionInout
                        )
                    })
                    .map(|(_, arg)| arg);
                for value in written.chain(&call.return_deref) {
                    if let Some(var) = value.variable_referenced() {
                        self.0.entry(var).or_default().count += 1;
                    }
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &Ir, _: &Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}
