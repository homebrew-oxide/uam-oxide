// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Optimizations behind the register allocation.

use uam_nv50::{
    BlockId, CondCode, DataFile, DataType, EdgeKind, InsnId, Modifier, Op, Program, ValueId,
};

use crate::def_uses;

/// Replaces short conditional blocks by instructions with a predicate.
#[doc(alias = "FlatteningPass")]
pub(super) fn flatten(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        if !flatten_conditional(prog, bb) {
            shorten_branches(prog, bb);
        }
    }
}

/// Whether a condition only depends on constants, so all threads go the same way.
#[doc(alias = "isConstantCondition")]
fn is_constant(prog: &Program, predicate: ValueId) -> bool {
    let set = prog.unique_insn(predicate);
    let Some(set) = set.filter(|&set| prog[set].op == Op::Set && prog[set].src(2).is_none()) else {
        return false;
    };
    prog[set].src_values().take(2).all(|src| {
        if let Some(load) = prog.unique_insn(src) {
            return matches!(prog[load].op, Op::Mov | Op::Load)
                && !prog[load].src_ref(0).is_indirect(0)
                && is_constant_file(prog.src_file(load, 0));
        }
        let reg = &prog[src].reg;
        let unit = reg.id().wrapping_mul(reg.size.min(4).into()) >> DataFile::Gpr.unit();
        is_constant_file(reg.file) || reg.file == DataFile::Gpr && unit > prog.max_gpr
    })
}

fn is_constant_file(file: DataFile) -> bool {
    matches!(file, DataFile::Immediate | DataFile::MemoryConst)
}

#[doc(alias = "tryPredicateConditional")]
fn flatten_conditional(prog: &mut Program, bb: BlockId) -> bool {
    let mask = prog.initiates_simple_conditional(bb);
    let Some(exit) = prog[bb].exit().filter(|_| mask != 0) else {
        return false;
    };
    let Some(predicate) = prog[exit].predicate() else {
        return false;
    };
    let limit = if is_constant(prog, predicate) { 4 } else { 12 };
    let cc = prog[exit].cc;
    let ways = prog.func.cfg.outgoing(bb).zip([(1, cc), (2, cc.inverse())]);
    let ways: Vec<_> = ways
        .filter(|(_, (bit, _))| mask & bit != 0)
        .map(|((bb, _), (_, cc))| (bb, cc))
        .collect();
    for &(way, _) in &ways {
        let is_short = prog.block_insns(way).nth(limit).is_none();
        if !is_short
            || !prog
                .block_insns(way)
                .all(|insn| may_predicate(prog, insn, predicate))
        {
            return false;
        }
    }
    for &(way, cc) in &ways {
        add_predicate(prog, way, cc, predicate);
    }
    if let Some(join_at) = prog[bb].join_at.take() {
        prog.remove(join_at);
    }
    if let Some(exit) = prog[bb].exit() {
        remove_flow(prog, exit);
    }
    true
}

#[doc(alias = "mayPredicate")]
fn may_predicate(prog: &Program, insn: InsnId, predicate: ValueId) -> bool {
    if prog[insn].is_pseudo() {
        return true;
    }
    let mut defs = prog[insn].def_values();
    prog.may_predicate(insn) && !defs.any(|def| prog.value_equals(def, predicate, false))
}

#[doc(alias = "predicateInstructions")]
fn add_predicate(prog: &mut Program, bb: BlockId, cc: CondCode, predicate: ValueId) {
    let insns: Vec<_> = prog.block_insns(bb).collect();
    for insn in insns {
        if !prog.is_nop(insn) {
            prog.set_predicate(insn, cc, predicate);
        }
    }
    if let Some(exit) = prog[bb].exit() {
        remove_flow(prog, exit);
    }
}

/// Removes the jump at the end of a block, and its condition if nothing else needs it.
#[doc(alias = "removeFlow")]
fn remove_flow(prog: &mut Program, exit: InsnId) {
    let next = prog[exit]
        .bb()
        .and_then(|bb| prog.func.cfg.outgoing(bb).next());
    match prog[exit].op {
        Op::Bra if !matches!(next, Some((_, EdgeKind::Cross | EdgeKind::Back))) => {}
        Op::Join => {}
        _ => return,
    }
    let predicate = prog[exit].predicate();
    prog.delete_insn(exit);
    let Some(predicate) = predicate.filter(|&value| prog[value].ref_count() == 0) else {
        return;
    };
    let set = prog.unique_insn(predicate);
    let register = prog[predicate].join;
    prog[register].reg.set_id(-1);
    if let Some(set) = set.filter(|&set| prog.is_dead(set)) {
        prog.delete_insn(set);
    }
}

/// Jumps directly to where the target of a jump jumps to.
#[doc(alias = "tryPropagateBranch")]
fn shorten_branches(prog: &mut Program, bb: BlockId) {
    let mut next = prog[bb].exit();
    while let Some(branch) = next.filter(|&insn| prog[insn].op == Op::Bra) {
        next = prog[branch].prev();
        let target = prog[branch].flow().and_then(|flow| flow.block());
        let Some(target) = target.filter(|&target| prog[target].insn_count() == 1) else {
            continue;
        };
        let Some(exit) = prog[target].exit() else {
            continue;
        };
        let op = prog[exit].op;
        if !matches!(op, Op::Bra | Op::Join | Op::Exit) || prog[exit].predicate().is_some() {
            continue;
        }
        let Some(behind) = prog[exit].flow().map(|flow| flow.target) else {
            continue;
        };
        prog[branch].op = op;
        if let Some(flow) = prog[branch].flow_mut() {
            flow.target = behind;
        }
        if prog.func.cfg.incident_count(target) == 1 {
            prog.remove(exit);
        }
    }
}

/// Lets multiplications with an addition into the same register take a constant.
#[doc(alias = "PostRaLoadPropagation")]
#[doc(alias = "handleMADforNVC0")]
pub(super) fn propagate_loads(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        let mut next = prog[bb].first();
        while let Some(insn) = next {
            next = prog[insn].next();
            if matches!(prog[insn].op, Op::Mad | Op::Fma) {
                propagate_constant(prog, insn);
            }
        }
    }
}

fn propagate_constant(prog: &mut Program, mad: InsnId) {
    let id = |value: Option<ValueId>| value.map(|value| prog[value].reg.id());
    let insn = &prog[mad];
    let is_plain = |s: usize| insn.src_ref(s).mods | Modifier::NEG == Modifier::NEG;
    if prog.def_file(mad, 0) != DataFile::Gpr
        || (0..3).any(|s| prog.src_file(mad, s) != DataFile::Gpr)
        || id(insn.def(0)) != id(insn.src(2))
        || insn.d_type != DataType::F32
        || !is_plain(2)
    {
        return;
    }
    let Some(constant) = (0..2).find(|&s| prog.src_immediate(mad, s).is_some()) else {
        return;
    };
    if !is_plain(1 - constant) {
        return;
    }
    if constant == 0 {
        prog.swap_sources(mad, 0, 1);
    }
    let Some(load) = prog[mad].src(1).and_then(|src| prog[src].insn()) else {
        return;
    };
    let value = prog[load].src(0);
    prog.set_src(mad, 1, value);
    if (0..prog[load].defs().len()).all(|d| def_uses(prog, load, d) == 0) {
        prog.delete_insn(load);
    }
}

/// Moves instructions that can start in the same cycle next to each other.
#[doc(alias = "PostRADualIssue")]
pub(super) fn pair(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        let mut next = prog[bb].entry();
        while let Some(insn) = next {
            next = prog[insn].next();
            let Some(second) = next else { break };
            if is_fixed(prog, second) || prog.can_dual_issue(insn, second) {
                continue;
            }
            let mut other = prog[second].next();
            while let Some(check) = other.filter(|&check| !is_fixed(prog, check)) {
                if prog.can_dual_issue(insn, check) && can_move_behind(prog, check, insn) {
                    while let Some(prev) = prog[check].prev().filter(|&prev| prev != insn) {
                        prog.permute_adjacent(prev, check);
                    }
                    next = Some(check);
                    break;
                }
                other = prog[check].next();
            }
        }
    }
}

fn is_fixed(prog: &Program, insn: InsnId) -> bool {
    prog[insn].fixed || prog[insn].join || prog[insn].op.is_flow()
}

/// Whether an instruction can move up until it follows `first`.
#[doc(alias = "isChainedCommutationLegal")]
fn can_move_behind(prog: &Program, insn: InsnId, first: InsnId) -> bool {
    std::iter::successors(prog[insn].prev(), |&prev| prog[prev].prev())
        .take_while(|&prev| prev != first)
        .all(|prev| prog.is_commutation_legal(prev, insn))
}
