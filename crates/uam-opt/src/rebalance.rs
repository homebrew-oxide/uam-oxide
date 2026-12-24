// SPDX-License-Identifier: MIT
// Copyright (C) 2014 Intel Corporation

use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut};
use uam_ir::{Expr, Inst, Ir, NodeId, Op, Rvalue};
use uam_types::Type;

/// Makes a balanced tree of a chain such as `a + (b + (c + d))`, so that fewer temporaries live at
/// the same time.
pub fn do_rebalance_tree(ir: &mut Ir) -> bool {
    let mut v = Rebalance { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct Rebalance {
    progress: bool,
}

impl VisitorMut for Rebalance {
    const REPLACE: Replace = Replace::Enter;

    /// The original leaves the outermost operation of an assignment out.
    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        };
        match assign.lhs.variable_referenced() {
            Some(var) if ir[var].data.invariant || ir[var].data.precise => Flow::Skip,
            _ => Flow::Continue,
        }
    }

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Expr(e) = value
            && is_reduction_operation(e.op)
            && is_reduction(value)
            && let Rvalue::Expr(e) = std::mem::replace(value, Rvalue::Error)
        {
            let (tree, has_new_root) = rebalance(e);
            *value = tree;
            if has_new_root {
                update_types(value);
                self.progress = true;
            }
        }
    }
}

fn is_reduction_operation(op: Op) -> bool {
    matches!(
        op,
        Op::Add
            | Op::Mul
            | Op::BitAnd
            | Op::BitXor
            | Op::BitOr
            | Op::LogicAnd
            | Op::LogicXor
            | Op::LogicOr
            | Op::Min
            | Op::Max
    )
}

/// Whether there are at least three operations and all of them are the same.
fn is_reduction(root: &Rvalue) -> bool {
    let mut first: Option<(Op, Type)> = None;
    let mut operations = 0;
    let mut has_constant = false;
    let is_other = root.any(&mut |value| match value {
        Rvalue::Constant(_) => std::mem::replace(&mut has_constant, true),
        Rvalue::Index(_) | Rvalue::Field(_) => true,
        Rvalue::Expr(e) => {
            operations += 1;
            e.ty.is_matrix()
                || e.operands.iter().take(2).any(|o| o.ty().is_matrix())
                || !is_reduction_operation(e.op)
                || *first.get_or_insert((e.op, e.ty)) != (e.op, e.ty)
        }
        _ => false,
    });
    !is_other && operations > 2
}

/// Returns the tree and whether another operation than before is its root. Turns the tree into a
/// list of operands and that into a tree with the algorithm of Day, Stout and Warren.
fn rebalance(root: Expr) -> (Rvalue, bool) {
    let (op, ty) = (root.op, root.ty);
    let combine = |a, b| Rvalue::expr(op, ty, vec![a, b]);
    let mut leaves = Vec::new();
    let mut operands = root.operands.into_iter();
    operands
        .by_ref()
        .take(1)
        .for_each(|left| flatten(left, &mut leaves));
    let root_id = leaves.len() - 1;
    operands.for_each(|right| flatten(right, &mut leaves));
    // The operations on the right spine, each with its number in the list and its left operand.
    let last = leaves.pop();
    let mut spine: Vec<_> = leaves.into_iter().enumerate().collect();
    let mut n = spine.len();
    while n / 2 > 0 {
        let pairs = n / 2;
        let mut rest = spine.into_iter();
        let mut shorter = Vec::new();
        for _ in 0..pairs {
            if let (Some((_, a)), Some((id, b))) = (rest.next(), rest.next()) {
                shorter.push((id, combine(a, b)));
            }
        }
        shorter.extend(rest);
        spine = shorter;
        n -= pairs + 1;
    }
    let new_root = spine.first().map(|(id, _)| *id);
    let tail = last.unwrap_or(Rvalue::Error);
    let tree = spine
        .into_iter()
        .rfold(tail, |right, (_, left)| combine(left, right));
    (tree, new_root != Some(root_id))
}

#[doc(alias = "tree_to_vine")]
fn flatten(value: Rvalue, leaves: &mut Vec<Rvalue>) {
    match value {
        Rvalue::Expr(e) => {
            for operand in e.operands {
                flatten(operand, leaves);
            }
        }
        _ => leaves.push(value),
    }
}

/// Operations between scalars have a scalar result again.
fn update_types(value: &mut Rvalue) {
    for operand in value.operands_mut() {
        update_types(operand);
    }
    if let Rvalue::Expr(e) = value {
        let rows = e.operands.iter().map(|o| o.ty().vector_elements).max();
        e.ty = Type::instance(e.ty.base, rows.unwrap_or(1).into(), 1, 0, false);
    }
}
