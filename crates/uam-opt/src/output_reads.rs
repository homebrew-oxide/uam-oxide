// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Vincent Lejeune
// Copyright (C) 2012 Intel Corporation

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};
use uam_types::{Stage, table_order};

/// Uses temporaries in the place of outputs and copies them to the outputs at the end, because the
/// target cannot read outputs.
pub fn lower_output_reads(ir: &mut Ir, stage: Stage) {
    // Outputs are shared with other invocations there.
    if stage == Stage::TessCtrl {
        return;
    }
    let body = ir.body;
    let mut v = OutputReads {
        temporaries: HashMap::new(),
        copies: Vec::new(),
    };
    visit_list_mut(&mut v, ir, body);
}

struct OutputReads {
    temporaries: HashMap<VarId, VarId>,
    /// The outputs and their temporaries.
    copies: Vec<(VarId, VarId)>,
}

impl OutputReads {
    /// Makes the assignments, in the order in which the original has them.
    fn copies(&self, ir: &mut Ir) -> Vec<NodeId> {
        let names: Vec<_> = self.copies.iter().map(|&(var, _)| ir[var].name()).collect();
        table_order(&names)
            .into_iter()
            .map(|i| {
                let (output, temp) = self.copies[i];
                let assign = Assign::new(ir.deref(output), ir.deref(temp), None);
                ir.new_node(Inst::Assign(assign))
            })
            .collect()
    }
}

impl VisitorMut for OutputReads {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        let Rvalue::Var(deref) = value else {
            return Flow::Continue;
        };
        let output = deref.var;
        let data = ir[output].data;
        if data.mode != VarMode::ShaderOut || data.fb_fetch_output {
            return Flow::Continue;
        }
        if let Some(&temp) = self.temporaries.get(&output) {
            deref.var = temp;
            return Flow::Continue;
        }
        let name = ir[output].name();
        let temp = ir.new_var(ir[output].ty, name, VarMode::Temporary);
        ir[temp].data.invariant = data.invariant;
        ir[temp].data.precise = data.precise;
        ir[temp].data.precision = data.precision;
        self.temporaries.insert(output, temp);
        self.copies.push((output, temp));
        if let Some(output) = ir[output].node {
            let declaration = ir.new_node(Inst::Variable(temp));
            ir.insert_after(output, declaration);
        }
        deref.var = temp;
        Flow::Continue
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Return(_) | Inst::EmitVertex(_) = inst {
            for copy in self.copies(ir) {
                ir.insert_before(node, copy);
            }
        }
        Flow::Continue
    }

    fn leave_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        if ir.function_name(sig) == "main" {
            for copy in self.copies(ir) {
                ir.push_tail(ir[sig].body, copy);
            }
        }
        Flow::Continue
    }
}
