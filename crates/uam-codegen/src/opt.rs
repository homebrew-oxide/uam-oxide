// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Optimizations of the machine IR.

mod algebraic;
mod constant;
mod cse;
mod dead_code;
mod late;
mod load;
mod memory;
mod post_ra;

use uam_nv50::{InsnId, Modifier, Op, Program, ValueId};

use crate::def_uses;

/// A step of the optimizer.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// The name in the original.
    pub name: &'static str,
    /// The lowest level that runs the step.
    pub level: u32,
    pub run: fn(&mut Program),
}

const fn step(name: &'static str, level: u32, run: fn(&mut Program)) -> Step {
    Step { name, level, run }
}

/// The steps of [`optimize_ssa`] in order.
pub const SSA_STEPS: [Step; 15] = [
    step("DeadCodeElim", 1, dead_code::eliminate),
    step("CopyPropagation", 1, propagate_copies),
    step("MergeSplits", 1, merge_splits),
    step("GlobalCSE", 2, cse::global),
    step("LocalCSE", 1, cse::local),
    step("AlgebraicOpt", 2, algebraic::simplify),
    step("ModifierFolding", 2, algebraic::fold_modifiers),
    step("ConstantFolding", 1, constant::fold),
    step("Split64BitOpPreRA", 0, late::split_wide_multiplications),
    step("LateAlgebraicOpt", 2, late::simplify),
    step("LoadPropagation", 1, load::propagate),
    step("IndirectPropagation", 1, load::propagate_indirect),
    step("MemoryOpt", 2, memory::combine),
    step("LocalCSE", 2, cse::local),
    step("DeadCodeElim", 0, dead_code::eliminate),
];

/// Optimizes a program in SSA form.
#[doc(alias = "optimizeSSA")]
pub fn optimize_ssa(prog: &mut Program, level: u32) {
    for step in SSA_STEPS.iter().filter(|step| step.level <= level) {
        (step.run)(prog);
    }
}

/// The steps of [`optimize_post_ra`] in order.
pub const POST_RA_STEPS: [Step; 3] = [
    step("FlatteningPass", 2, post_ra::flatten),
    step("PostRaLoadPropagation", 2, post_ra::propagate_loads),
    step("PostRADualIssue", 2, post_ra::pair),
];

/// Optimizes a program that has its registers.
#[doc(alias = "optimizePostRA")]
pub fn optimize_post_ra(prog: &mut Program, level: u32) {
    for step in POST_RA_STEPS.iter().filter(|step| step.level <= level) {
        (step.run)(prog);
    }
}

/// Visits the instructions of all blocks except for the phi functions.
fn for_each_insn(prog: &mut Program, mut visit: impl FnMut(&mut Program, InsnId)) {
    for bb in prog.func.cfg.dfs(true) {
        let mut next = prog[bb].entry();
        while let Some(insn) = next {
            next = prog[insn].next();
            visit(prog, insn);
        }
    }
}

/// The instruction that writes an operand.
fn origin(prog: &Program, insn: InsnId, s: usize) -> Option<InsnId> {
    prog[prog[insn].src(s)?].insn()
}

/// The only instruction that writes an operand.
fn unique_origin(prog: &Program, insn: InsnId, s: usize) -> Option<InsnId> {
    prog.unique_insn(prog[insn].src(s)?)
}

/// Replaces an instruction that only copies a value by that value.
fn replace_with(prog: &mut Program, insn: InsnId, value: ValueId) {
    prog.replace_def(insn, 0, value, Modifier::NONE, false);
    prog.delete_insn(insn);
}

#[doc(alias = "CopyPropagation")]
fn propagate_copies(prog: &mut Program) {
    for_each_insn(prog, |prog, mov| {
        let insn = &prog[mov];
        let (Some(dst), Some(src)) = (insn.def(0), insn.src(0)) else {
            return;
        };
        let is_copy = insn.op == Op::Mov
            && !insn.fixed
            && insn.predicate().is_none()
            && prog[src].is_lvalue()
            && prog[dst].reg.file == prog[src].reg.file
            && prog[dst].reg.id() < 0;
        let origin = prog[src].insn();
        if is_copy && origin.is_some_and(|origin| prog[origin].op != Op::Phi) {
            replace_with(prog, mov, src);
        }
    });
}

/// Removes merges of values that were just split.
#[doc(alias = "MergeSplits")]
fn merge_splits(prog: &mut Program) {
    for_each_insn(prog, |prog, merge| {
        if prog[merge].op != Op::Merge || prog[merge].d_type.size() != 8 {
            return;
        }
        let origins = [0, 1].map(|s| origin(prog, merge, s));
        let [Some(low), Some(high)] = origins else {
            return;
        };
        if low != high || prog[low].op != Op::Split {
            return;
        }
        if let Some(value) = prog[low].src(0) {
            replace_with(prog, merge, value);
        }
    });
}
