// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Common subexpressions.

use std::collections::HashMap;

use uam_nv50::{BlockId, InsnId, Modifier, Op, Program};

use super::origin;

/// Moves what all ways to a block compute behind the phi functions of the block.
#[doc(alias = "GlobalCSE")]
pub(super) fn global(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        let mut next = prog[bb].phi();
        while let Some(phi) = next.filter(|&phi| prog[phi].op == Op::Phi) {
            next = prog[phi].next();
            if let Some(insn) = common_origin(prog, phi) {
                let result = prog[phi].def(0);
                let join = prog[bb].entry();
                let join = join.filter(|&entry| prog[entry].op == Op::Join);
                prog.remove(insn);
                match join {
                    Some(join) => prog.insert_after(join, insn),
                    None => prog.insert_head(bb, insn),
                }
                prog.set_def(insn, 0, result);
                prog.delete_insn(phi);
            }
        }
    }
}

/// The first of the instructions that write the operands of a phi function if they are all equal
/// and nothing else needs them.
fn common_origin(prog: &Program, phi: InsnId) -> Option<InsnId> {
    let is_only_use = |s| {
        let src = prog[phi].src(s);
        src.is_some_and(|src| prog[src].ref_count() <= 1)
    };
    let first = origin(prog, phi, 0).filter(|_| is_only_use(0))?;
    if prog.def_count(first, 0xff) > 1 {
        return None;
    }
    let count = prog[phi].src_values().count();
    let all_equal = (1..count).all(|s| {
        is_only_use(s) && origin(prog, phi, s).is_some_and(|insn| prog.is_result_equal(insn, first))
    });
    all_equal.then_some(first)
}

/// Replaces instructions that compute the same as an earlier one in the block.
#[doc(alias = "LocalCSE")]
pub(super) fn local(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        while replace_equal(prog, bb) {}
    }
}

fn replace_equal(prog: &mut Program, bb: BlockId) -> bool {
    let insns: Vec<_> = prog.block_insns(bb).collect();
    for (serial, &insn) in insns.iter().enumerate() {
        prog[insn].serial = serial as i32;
    }
    let mut replaced = false;
    // Only for instructions without a register among the operands.
    let mut seen: HashMap<Op, Vec<InsnId>> = HashMap::new();
    for insn in insns {
        if !prog[insn].fixed {
            let registers = prog[insn].src_values().filter(|src| src.is_lvalue());
            let rarest = registers.min_by_key(|&src| prog[src].ref_count());
            let earlier = if let Some(src) = rarest {
                let users = prog[src].uses().iter().filter_map(|user| user.insn());
                let mut earlier = users.filter(|&user| {
                    prog[user].bb() == Some(bb) && prog[user].serial < prog[insn].serial
                });
                earlier.find(|&user| can_replace(prog, insn, user))
            } else {
                let same_op = seen.get(&prog[insn].op).into_iter().flatten();
                same_op
                    .copied()
                    .find(|&other| can_replace(prog, insn, other))
            };
            if let Some(earlier) = earlier {
                for d in 0..prog[insn].def_values().count() {
                    if let Some(value) = prog[earlier].def(d) {
                        prog.replace_def(insn, d, value, Modifier::NONE, false);
                    }
                }
                prog.delete_insn(insn);
                replaced = true;
                continue;
            }
        }
        seen.entry(prog[insn].op).or_default().push(insn);
    }
    replaced
}

#[doc(alias = "tryReplace")]
fn can_replace(prog: &Program, insn: InsnId, earlier: InsnId) -> bool {
    !prog[earlier].is_predicated() && prog.is_result_equal(insn, earlier)
}
