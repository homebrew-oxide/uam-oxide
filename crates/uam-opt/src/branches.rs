// SPDX-License-Identifier: MIT
// Copyright (C) 2010, 2013, 2014 Intel Corporation

//! Passes that make an `if` simpler.

use uam_ir::build::{logic_and, logic_not};
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Inst, Ir, NodeId, Rvalue};

/// Calls a function for each `if` behind the ones in it.
fn for_each_if(ir: &mut Ir, change: fn(&mut Ir, NodeId, &mut Inst) -> bool) -> bool {
    struct Ifs {
        change: fn(&mut Ir, NodeId, &mut Inst) -> bool,
        progress: bool,
    }

    impl VisitorMut for Ifs {
        fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
            Flow::Skip
        }

        fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
            self.progress |= (self.change)(ir, node, inst);
            Flow::Continue
        }
    }

    let mut v = Ifs {
        change,
        progress: false,
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

/// Removes an `if` that does nothing or whose condition is known. The first branch is never the
/// only one that is empty.
pub fn do_if_simplification(ir: &mut Ir) -> bool {
    for_each_if(ir, |ir, node, inst| {
        let &mut Inst::If(ref mut condition, then, otherwise) = inst else {
            return false;
        };
        if ir.is_empty(then) && ir.is_empty(otherwise) {
            ir.remove(node);
        } else if let Some(value) = condition.evaluate(ir) {
            ir.insert_list_before(node, if value.bool(0) { then } else { otherwise });
            ir.remove(node);
        } else if ir.is_empty(then) {
            *condition = logic_not(std::mem::replace(condition, Rvalue::Error));
            ir.append_list(then, otherwise);
        } else {
            return false;
        }
        true
    })
}

/// Makes one `if` of two that stand in each other.
pub fn opt_flatten_nested_if_blocks(ir: &mut Ir) -> bool {
    for_each_if(ir, |ir, _, inst| {
        let &mut Inst::If(ref mut condition, then, otherwise) = inst else {
            return false;
        };
        let Some(inner) = ir.first(then) else {
            return false;
        };
        if !ir.is_empty(otherwise) || ir.next(inner).is_some() {
            return false;
        }
        let Inst::If(_, inner_then, inner_otherwise) = ir[inner] else {
            return false;
        };
        if !ir.is_empty(inner_otherwise) {
            return false;
        }
        if let Inst::If(inner_condition, ..) = ir.take(inner) {
            let outer = std::mem::replace(condition, Rvalue::Error);
            *condition = logic_and(outer, inner_condition);
        }
        ir.clear(then);
        ir.append_list(then, inner_then);
        true
    })
}

/// Makes a `discard` with a condition of an `if` with nothing else in it.
pub fn opt_conditional_discard(ir: &mut Ir) -> bool {
    for_each_if(ir, |ir, node, inst| {
        let &mut Inst::If(ref mut condition, then, otherwise) = inst else {
            return false;
        };
        let Some(discard) = ir.first(then) else {
            return false;
        };
        if ir.next(discard).is_some() || !ir.is_empty(otherwise) {
            return false;
        }
        let Inst::Discard(inner) = &mut ir[discard] else {
            return false;
        };
        let outer = std::mem::replace(condition, Rvalue::Error);
        *inner = Some(match inner.take() {
            None => outer,
            Some(inner) => logic_and(outer, inner),
        });
        ir.remove(discard);
        ir.replace_with(node, discard);
        true
    })
}
