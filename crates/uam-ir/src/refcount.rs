// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use crate::visit::{At, Flow, Visitor, visit_list, visit_node};
use crate::{Inst, Ir, List, NodeId, Rvalue, SigId, VarId};

/// How often a variable is used.
#[doc(alias = "ir_variable_refcount_entry")]
#[derive(Clone, Debug, Default)]
pub struct VarUses {
    /// Whether the declaration stands in the instructions.
    pub declared: bool,
    /// How often it stands in a value, or is written.
    pub referenced: u32,
    pub assigned: u32,
    /// The assignments to it, up to the first other use.
    pub assignments: Vec<NodeId>,
}

/// The uses of all variables in a list of instructions.
#[doc(alias = "ir_variable_refcount_visitor")]
#[derive(Clone, Debug, Default)]
pub struct Uses {
    pub vars: HashMap<VarId, VarUses>,
}

impl Uses {
    pub fn of_list(ir: &Ir, list: List) -> Self {
        let mut uses = Self::default();
        visit_list(&mut uses, ir, list);
        uses
    }

    pub fn of_node(ir: &Ir, node: NodeId) -> Self {
        let mut uses = Self::default();
        visit_node(&mut uses, ir, node);
        uses
    }

    fn entry(&mut self, var: VarId) -> &mut VarUses {
        self.vars.entry(var).or_default()
    }
}

impl Visitor for Uses {
    fn variable(&mut self, _: &Ir, var: VarId) -> Flow {
        self.entry(var).declared = true;
        Flow::Continue
    }

    fn enter_value(&mut self, _: &Ir, value: &Rvalue, _: At) -> Flow {
        if let Some(var) = value.as_var() {
            self.entry(var).referenced += 1;
        }
        Flow::Continue
    }

    /// Parameters are not declared in the body.
    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        visit_list(self, ir, ir[sig].body);
        Flow::Skip
    }

    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Assign(assign) = &ir[node]
            && let Some(var) = assign.lhs.variable_referenced()
        {
            let uses = self.entry(var);
            uses.assigned += 1;
            if uses.referenced == uses.assigned {
                uses.assignments.push(node);
            }
        }
        Flow::Continue
    }
}
