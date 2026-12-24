// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{BlockId, DataType, EdgeKind, FlowTarget, Op, Program};

use super::phis;

/// Copies each operand of a phi function at the end of the block that it comes from.
///
/// Then the operands are never live at the same time as the result, and all of them can get the
/// same register.
#[doc(alias = "PhiMovesPass")]
pub fn insert_moves(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        split_edges(prog, bb);
        for (j, origin) in origins(prog, bb).into_iter().enumerate() {
            if !prog.is_terminated(origin) {
                let bra = prog.new_flow(Op::Bra, FlowTarget::Block(bb));
                prog.insert_tail(origin, bra);
            }
            for phi in phis(prog, bb) {
                let (Some(def), Some(exit)) = (prog[phi].def(0), prog[origin].exit()) else {
                    continue;
                };
                let copy = prog.new_lvalue_like(def);
                let ty = DataType::of_size(prog[copy].reg.size.into());
                let mov = prog.new_insn(Op::Mov, ty);
                prog.set_src(mov, 0, prog[phi].src(j));
                prog.set_def(mov, 0, copy);
                prog.set_src(phi, j, copy);
                prog.insert_before(exit, mov);
            }
        }
    }
}

fn origins(prog: &Program, bb: BlockId) -> Vec<BlockId> {
    prog.func.cfg.incident(bb).map(|edge| edge.0).collect()
}

/// Whether an edge starts at a block with several successors and ends at one with several
/// predecessors. A copy for this edge only does not fit in either block.
#[doc(alias = "needNewElseBlock")]
fn is_critical(prog: &Program, origin: BlockId, bb: BlockId) -> bool {
    let cfg = &prog.func.cfg;
    let is_forward = |kind| matches!(kind, EdgeKind::Tree | EdgeKind::Forward);
    cfg.incident_count(bb) > 1
        && cfg
            .outgoing(origin)
            .filter(|edge| is_forward(edge.1))
            .count()
            == 2
}

/// Puts a new block on each critical edge to `bb`.
fn split_edges(prog: &mut Program, bb: BlockId) {
    let old_origins = origins(prog, bb);
    let critical: Vec<_> = old_origins
        .iter()
        .copied()
        .filter(|&origin| is_critical(prog, origin, bb))
        .collect();
    if critical.is_empty() {
        return;
    }
    // The operands of a phi function are in the order of the edges, which changes.
    let phis = phis(prog, bb);
    let mut operands = Vec::new();
    for (j, &origin) in old_origins.iter().enumerate() {
        let values: Vec<_> = phis.iter().map(|&phi| prog[phi].src(j)).collect();
        operands.push((origin, values));
    }
    for &origin in critical.iter().rev() {
        let new = prog.new_block();
        let cfg = &mut prog.func.cfg;
        cfg.detach(origin, bb);
        cfg.attach(origin, new, EdgeKind::Tree);
        cfg.attach(new, bb, EdgeKind::Forward);
        if let Some(exit) = prog[origin].exit()
            && let Some(flow) = prog[exit].flow_mut()
            && flow.target == FlowTarget::Block(bb)
        {
            flow.target = FlowTarget::Block(new);
        }
        if let Some(entry) = operands.iter_mut().find(|entry| entry.0 == origin) {
            entry.0 = new;
        }
    }
    for (j, origin) in origins(prog, bb).into_iter().enumerate() {
        let Some((_, values)) = operands.iter().find(|entry| entry.0 == origin) else {
            continue;
        };
        for (&phi, &value) in phis.iter().zip(values) {
            prog.set_src(phi, j, value);
        }
    }
}
