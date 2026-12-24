// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashSet;

use uam_ir::build::{Emitter, logic_and, logic_not};
use uam_ir::visit::{At, Flow, Visitor, VisitorMut, visit_list, visit_list_mut};
use uam_ir::{Assign, Deref, Inst, Ir, List, NodeId, Rvalue, VarId, VarMode};
use uam_types::{Stage, Type};

/// Replaces each `if` that stands in more than `max_depth` other ones by assignments with a
/// condition, if there is nothing in it but assignments.
pub fn lower_if_to_cond_assign(ir: &mut Ir, stage: Stage, max_depth: u32) -> bool {
    let mut v = IfToCondAssign {
        stage,
        max_depth,
        depth: 0,
        moved: HashSet::new(),
        conditions: HashSet::new(),
        progress: false,
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct IfToCondAssign {
    stage: Stage,
    max_depth: u32,
    depth: u32,
    /// The assignments that have their condition.
    moved: HashSet<NodeId>,
    /// The variables with the conditions.
    #[doc(alias = "condition_variables")]
    conditions: HashSet<VarId>,
    progress: bool,
}

/// Stops at something that cannot have a condition.
#[doc(alias = "check_ir_node")]
struct FindUnsupported {
    stage: Stage,
}

impl Visitor for FindUnsupported {
    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match ir[node] {
            Inst::Assign(_) | Inst::If(..) => Flow::Continue,
            _ => Flow::Stop,
        }
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        match value.as_var() {
            Some(var)
                if self.stage == Stage::TessCtrl && ir[var].data.mode == VarMode::ShaderOut =>
            {
                Flow::Stop
            }
            _ => Flow::Continue,
        }
    }
}

impl IfToCondAssign {
    #[doc(alias = "move_block_to_cond_assign")]
    fn move_block(&mut self, ir: &mut Ir, node: NodeId, condition: Deref, list: List) {
        for moved in ir.nodes(list) {
            if let Inst::Assign(assign) = &mut ir[moved]
                && self.moved.insert(moved)
            {
                let writes_condition = assign
                    .lhs
                    .variable_referenced()
                    .is_some_and(|var| self.conditions.contains(&var));
                if let Some(own) = assign.condition.take() {
                    assign.condition = Some(logic_and(condition, own));
                } else if writes_condition {
                    let rhs = std::mem::replace(&mut assign.rhs, Rvalue::Error);
                    assign.rhs = logic_and(condition, rhs);
                } else {
                    assign.condition = Some(condition.into());
                }
            }
            ir.remove(moved);
            ir.insert_before(node, moved);
        }
        self.conditions.insert(condition.var);
    }
}

impl VisitorMut for IfToCondAssign {
    fn enter(&mut self, _: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::If(..) = inst {
            self.depth += 1;
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let &mut Inst::If(ref mut condition, then, otherwise) = inst else {
            return Flow::Continue;
        };
        self.depth -= 1;
        if self.depth < self.max_depth {
            return Flow::Continue;
        }
        let mut find = FindUnsupported { stage: self.stage };
        if [then, otherwise].map(|list| visit_list(&mut find, ir, list)) != [Flow::Continue; 2] {
            return Flow::Continue;
        }
        let condition = std::mem::replace(condition, Rvalue::Error);
        let mut to = Emitter::before(ir, node);
        let then_condition = to.temp(Type::BOOL);
        to.emit(Inst::Assign(Assign::new(then_condition, condition, None)));
        self.move_block(ir, node, then_condition, then);
        if !ir.is_empty(otherwise) {
            let else_condition = Emitter::before(ir, node).temp_with(logic_not(then_condition));
            self.move_block(ir, node, else_condition, otherwise);
        }
        ir.remove(node);
        self.progress = true;
        Flow::Continue
    }
}
