// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Flow, Replace, VisitorMut, visit_list_mut, visit_value_mut};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, VarMode};

/// Calculates what is made of constants only.
pub fn do_constant_folding(ir: &mut Ir) -> bool {
    let mut v = ConstantFolding { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

/// Calculates a value if all of its operands are constants.
#[doc(alias = "ir_constant_fold")]
pub(crate) fn fold(ir: &Ir, value: &mut Rvalue) -> bool {
    let is_constant = |value: &Rvalue| value.as_constant().is_some();
    let foldable = match value {
        Rvalue::Constant(_) | Rvalue::Var(_) => false,
        Rvalue::Expr(e) => e.operands.iter().all(is_constant),
        Rvalue::Swizzle(s) => is_constant(&s.value),
        Rvalue::Index(i) => is_constant(&i.array) && is_constant(&i.index),
        _ => true,
    };
    if !foldable {
        return false;
    }
    let constant = value.evaluate(ir);
    let folded = constant.is_some();
    if let Some(constant) = constant {
        *value = constant.into();
    }
    folded
}

struct ConstantFolding {
    progress: bool,
}

impl ConstantFolding {
    /// Folds a condition. A condition that is always true goes away, one that is always false takes
    /// the instruction with it.
    fn condition(&mut self, ir: &mut Ir, node: NodeId, condition: &mut Option<Rvalue>) {
        let Some(value) = condition else {
            return;
        };
        visit_value_mut(self, ir, value, At::read(node));
        self.replace(ir, value, At::read(node));
        if let Some(constant) = value.as_constant() {
            if constant.bool(0) {
                *condition = None;
            } else {
                ir.remove(node);
            }
            self.progress = true;
        }
    }
}

impl VisitorMut for ConstantFolding {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        self.progress |= fold(ir, value);
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Discard(condition) => self.condition(ir, node, condition),
            Inst::Assign(assign) => {
                visit_value_mut(self, ir, &mut assign.rhs, At::read(node));
                self.replace(ir, &mut assign.rhs, At::read(node));
                self.condition(ir, node, &mut assign.condition);
            }
            Inst::Call(call) => {
                let parameters = ir[call.callee].parameters.clone();
                for (parameter, arg) in parameters.into_iter().zip(&mut call.args) {
                    if matches!(
                        ir[parameter].data.mode,
                        VarMode::FunctionIn | VarMode::ConstIn
                    ) {
                        self.replace(ir, arg, At::read(node));
                    }
                }
                // The original does not count this as progress.
                if let Some(value) = ir.evaluate_call(call.callee, &call.args)
                    && let Some(result) = call.return_deref.take()
                {
                    *inst = Inst::Assign(Assign::new(result, value, None));
                }
            }
            _ => return Flow::Continue,
        }
        Flow::Skip
    }
}
