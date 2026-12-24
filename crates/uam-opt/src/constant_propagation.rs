// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut, visit_value_mut,
};
use uam_ir::{Assign, Constant, Inst, Ir, List, NodeId, Rvalue, SigId, VarId, VarMode};

use crate::constant_folding::fold;

/// Uses the constants that were written to a scalar or a vector where it is read.
pub fn do_constant_propagation(ir: &mut Ir) -> bool {
    let mut v = ConstantPropagation::default();
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

/// The bits of the components of variables that are known.
type Known = HashMap<VarId, [Option<u64>; 4]>;

#[derive(Default)]
struct ConstantPropagation {
    #[doc(alias = "acp")]
    known: Known,
    /// The components of variables that the current block writes.
    kills: HashMap<VarId, u32>,
    killed_all: bool,
    progress: bool,
}

impl ConstantPropagation {
    #[doc(alias = "constant_folding")]
    fn fold(&mut self, ir: &Ir, value: &mut Rvalue) {
        self.progress |= fold(ir, value);
        if value.as_var().is_some()
            && !value.ty().is_array()
            && let Some(constant) = value.evaluate(ir)
        {
            *value = constant.into();
            self.progress = true;
        }
    }

    #[doc(alias = "constant_propagation")]
    fn propagate(&self, value: &Rvalue) -> Option<Constant> {
        let ty = value.ty();
        if !ty.is_scalar() && !ty.is_vector() {
            return None;
        }
        let (var, components) = match value {
            Rvalue::Var(d) => (d.var, [0, 1, 2, 3]),
            Rvalue::Swizzle(s) => (s.value.as_var()?, s.mask.components),
            _ => return None,
        };
        let known = self.known.get(&var)?;
        let mut values = [0; 16];
        for (value, component) in values
            .iter_mut()
            .zip(&components[..ty.components() as usize])
        {
            *value = known[usize::from(*component)]?;
        }
        Some(Constant::new(ty, values))
    }

    fn kill(&mut self, ir: &Ir, var: VarId, write_mask: u32) {
        if !ir[var].ty.is_vector() && !ir[var].ty.is_scalar() {
            return;
        }
        if let Some(known) = self.known.get_mut(&var) {
            for (i, component) in known.iter_mut().enumerate() {
                component.take_if(|_| write_mask & 1 << i != 0);
            }
        }
        *self.kills.entry(var).or_default() |= write_mask;
    }

    /// Visits a list with its own state and returns what the list writes.
    fn visit_block(
        &mut self,
        ir: &mut Ir,
        list: List,
        known: Known,
    ) -> (HashMap<VarId, u32>, bool) {
        let known = std::mem::replace(&mut self.known, known);
        let kills = std::mem::take(&mut self.kills);
        let killed_all = std::mem::replace(&mut self.killed_all, false);
        visit_list_mut(self, ir, list);
        self.known = known;
        (
            std::mem::replace(&mut self.kills, kills),
            std::mem::replace(&mut self.killed_all, killed_all),
        )
    }

    #[doc(alias = "handle_loop")]
    fn visit_loop(&mut self, ir: &mut Ir, body: List, known: Known) {
        let (kills, killed_all) = self.visit_block(ir, body, known);
        if killed_all {
            self.known.clear();
            self.killed_all = true;
        }
        for (var, mask) in kills {
            self.kill(ir, var, mask);
        }
    }

    fn add_constant(&mut self, ir: &Ir, assign: &Assign) {
        let (Some(var), Some(constant)) = (assign.lhs.as_var(), assign.rhs.as_constant()) else {
            return;
        };
        let ty = ir[var].ty;
        if assign.condition.is_some()
            || !ty.is_vector() && !ty.is_scalar()
            || matches!(
                ir[var].data.mode,
                VarMode::ShaderStorage | VarMode::ShaderShared
            )
        {
            return;
        }
        let known = self.known.entry(var).or_default();
        let written = (0..4).filter(|i| assign.write_mask & 1 << i != 0);
        for (from, i) in written.enumerate() {
            known[i] = Some(constant.values[from]);
        }
    }
}

impl VisitorMut for ConstantPropagation {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if at.in_assignee {
            return;
        }
        if let Some(constant) = self.propagate(value) {
            *value = constant.into();
            self.progress = true;
        }
        self.fold(ir, value);
    }

    fn enter_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        self.visit_block(ir, ir[sig].body, Known::new());
        Flow::Skip
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Call(call) => {
                let parameters = ir[call.callee].parameters.clone();
                for (parameter, arg) in parameters.into_iter().zip(&mut call.args) {
                    if matches!(
                        ir[parameter].data.mode,
                        VarMode::FunctionOut | VarMode::FunctionInout
                    ) {
                        continue;
                    }
                    // Only an argument that is not replaced as a whole is visited.
                    let before = std::mem::replace(&mut self.progress, false);
                    self.replace(ir, arg, At::read(node));
                    if !self.progress {
                        visit_value_mut(self, ir, arg, At::read(node));
                    }
                    self.progress |= before;
                }
                self.known.clear();
                self.killed_all = true;
                Flow::Skip
            }
            &mut Inst::If(ref mut condition, then, otherwise) => {
                visit_value_mut(self, ir, condition, At::read(node));
                self.replace(ir, condition, At::read(node));
                let blocks =
                    [then, otherwise].map(|list| self.visit_block(ir, list, self.known.clone()));
                if blocks.iter().any(|(_, killed_all)| *killed_all) {
                    self.known.clear();
                    self.killed_all = true;
                } else {
                    for (var, mask) in blocks.into_iter().flat_map(|(kills, _)| kills) {
                        self.kill(ir, var, mask);
                    }
                }
                Flow::Skip
            }
            &mut Inst::Loop(body) => {
                // Constants from in front of the loop count only if the loop does not write the
                // variable, which the first visit finds out.
                self.visit_loop(ir, body, Known::new());
                self.visit_loop(ir, body, self.known.clone());
                Flow::Skip
            }
            _ => Flow::Continue,
        }
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        };
        self.fold(ir, &mut assign.rhs);
        if let Some(var) = assign.lhs.variable_referenced() {
            let is_element = matches!(assign.lhs, Rvalue::Index(_));
            self.kill(ir, var, if is_element { !0 } else { assign.write_mask });
        }
        self.add_constant(ir, assign);
        Flow::Continue
    }
}
