// SPDX-License-Identifier: MIT
// Copyright (C) 2016 Intel Corporation

use uam_ir::visit::{Flow, VisitorMut, visit_list_mut};
use uam_ir::{Inst, Ir, NodeId};

/// Makes everything `invariant` or `precise` that goes into such a variable.
pub fn propagate_invariance(ir: &mut Ir) {
    let body = ir.body;
    loop {
        let mut v = Propagate { progress: false };
        visit_list_mut(&mut v, ir, body);
        if !v.progress {
            break;
        }
    }
}

struct Propagate {
    progress: bool,
}

impl VisitorMut for Propagate {
    fn enter(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            return Flow::Continue;
        };
        let Some(written) = assign.lhs.variable_referenced() else {
            return Flow::Skip;
        };
        let (invariant, precise) = (ir[written].data.invariant, ir[written].data.precise);
        if invariant || precise {
            for value in inst.values() {
                value.any(&mut |value| {
                    if let Some(var) = value.as_var() {
                        let data = &mut ir[var].data;
                        self.progress |= invariant && !data.invariant || precise && !data.precise;
                        data.invariant |= invariant;
                        data.precise |= precise;
                    }
                    false
                });
            }
        }
        Flow::Skip
    }
}
