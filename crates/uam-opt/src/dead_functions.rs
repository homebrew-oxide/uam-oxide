// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashSet;

use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Inst, Ir, NodeId, Rvalue, SigId};

/// Removes functions that nothing calls.
pub fn do_dead_functions(ir: &mut Ir) -> bool {
    let mut called = Called::default();
    visit_list(&mut called, ir, ir.body);
    let mut progress = false;
    for node in ir.nodes(ir.body) {
        let Inst::Function(function) = ir[node] else {
            continue;
        };
        let signatures = &mut ir[function].signatures;
        let before = signatures.len();
        signatures.retain(|sig| called.0.contains(sig));
        progress |= signatures.len() != before;
        if signatures.is_empty() {
            ir.remove(node);
            progress = true;
        }
    }
    progress
}

#[derive(Default)]
struct Called(HashSet<SigId>);

impl Visitor for Called {
    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        if ir.function_name(sig) == "main" {
            self.0.insert(sig);
        }
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Call(call) = &ir[node] {
            self.0.insert(call.callee);
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &Ir, _: &Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}
