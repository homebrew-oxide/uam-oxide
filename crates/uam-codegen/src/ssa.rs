// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The conversion to SSA form.

use std::collections::VecDeque;

use uam_nv50::{BitSet, BlockId, DataType, EdgeKind, InsnId, Op, Program, ValueId};

/// Gives each result its own register and adds phi functions where ways meet.
#[doc(alias = "convertToSSA")]
pub fn convert_to_ssa(prog: &mut Program) {
    let Some(root) = prog.func.cfg.root() else {
        return;
    };
    build_live_sets(prog, root);
    build_dominator_tree(prog, root);
    find_dominance_frontiers(prog);
    insert_phis(prog);
    rename(prog, root);
}

/// Finds the registers that each block and those behind it read before they write them.
#[doc(alias = "buildLiveSets")]
fn build_live_sets(prog: &mut Program, root: BlockId) {
    for _ in 0..=prog.func.loop_nesting_bound {
        let sequence = prog.func.cfg.next_sequence();
        live_sets_from(prog, root, sequence);
    }
    for bb in prog.blocks() {
        prog[bb].live_set.marker = false;
    }
}

/// A block whose successors are being visited.
struct Visit {
    bb: BlockId,
    successors: Vec<BlockId>,
    /// The number of successors whose sets were added.
    added: usize,
}

#[doc(alias = "buildLiveSetsPreSSA")]
fn live_sets_from(prog: &mut Program, root: BlockId, sequence: i32) {
    let open = |prog: &mut Program, bb: BlockId| {
        let size = prog.lvalues().len() as u32;
        prog[bb].live_set.allocate(size, false);
        let successors = prog.func.cfg.outgoing(bb).map(|edge| edge.0);
        Visit {
            bb,
            successors: successors.filter(|&next| next != bb).collect(),
            added: 0,
        }
    };
    let mut stack = vec![open(prog, root)];
    while let Some(visit) = stack.last_mut() {
        let bb = visit.bb;
        let Some(&next) = visit.successors.get(visit.added) else {
            let added = visit.added;
            finish_live_set(prog, bb, added != 0);
            stack.pop();
            continue;
        };
        if prog.func.cfg.visit(next, sequence) {
            stack.push(open(prog, next));
            continue;
        }
        let live = std::mem::take(&mut prog[next].live_set);
        let own = &mut prog[bb].live_set;
        if visit.added == 0 {
            own.copy_from(&live);
        } else {
            own.union_with(&live);
        }
        prog[next].live_set = live;
        visit.added += 1;
    }
}

fn finish_live_set(prog: &mut Program, bb: BlockId, has_successors: bool) {
    let size = prog.lvalues().len() as u32;
    let mut used = BitSet::new(size);
    let mut assigned = BitSet::new(size);
    let mut next = prog[bb].entry();
    while let Some(insn) = next {
        let insn = &prog[insn];
        for src in insn.src_values().filter(|src| src.is_lvalue()) {
            if !assigned.test(src.number()) {
                used.set(src.number());
            }
        }
        for def in insn.def_values() {
            assigned.set(def.number());
        }
        next = insn.next();
    }
    let live = &mut prog[bb].live_set;
    if !has_successors && !live.marker {
        live.fill(0);
    }
    live.marker = true;
    live.and_not(&assigned);
    live.union_with(&used);
}

/// Finds the closest block that dominates each block.
///
/// This is the algorithm of Cooper, Harvey and Kennedy. The original has another one, but there is
/// only one right result.
#[doc(alias = "DominatorTree")]
fn build_dominator_tree(prog: &mut Program, root: BlockId) {
    let cfg = &mut prog.func.cfg;
    let preorder = cfg.dfs(true);
    for (tag, &bb) in preorder.iter().enumerate() {
        cfg.set_tag(bb, tag as i32);
    }
    let postorder = cfg.dfs(false);
    let mut rank = vec![None; prog.blocks().len()];
    for (at, bb) in postorder.iter().enumerate() {
        rank[bb.0 as usize] = Some(at);
    }
    let last = postorder.len() - 1;
    let mut idom = vec![None; postorder.len()];
    idom[last] = Some(last);
    let mut changed = true;
    while changed {
        changed = false;
        for at in (0..last).rev() {
            let origins = prog.func.cfg.incident(postorder[at]);
            let origins = origins.filter_map(|(bb, _)| rank[bb.0 as usize]);
            let closest = origins
                .filter(|&origin| idom[origin].is_some())
                .reduce(|a, b| common_dominator(&idom, a, b));
            changed |= idom[at] != closest;
            idom[at] = closest;
        }
    }
    prog.func.dom_tree.insert(root);
    for &bb in &preorder[1..] {
        let closest = rank[bb.0 as usize].and_then(|at| idom[at]);
        if let Some(closest) = closest {
            let tree = &mut prog.func.dom_tree;
            tree.attach(postorder[closest], bb, EdgeKind::Tree);
        }
    }
}

fn common_dominator(idom: &[Option<usize>], mut a: usize, mut b: usize) -> usize {
    while a != b {
        let low = if a < b { &mut a } else { &mut b };
        *low = idom[*low].unwrap_or(idom.len() - 1);
    }
    a
}

/// Finds the first blocks that each block leads to without dominating them.
#[doc(alias = "findDominanceFrontiers")]
fn find_dominance_frontiers(prog: &mut Program) {
    for bb in prog.func.dom_tree.dfs(false) {
        let mut frontier: Vec<_> = prog.func.cfg.outgoing(bb).map(|edge| edge.0).collect();
        for (child, _) in prog.func.dom_tree.outgoing(bb) {
            frontier.extend(&prog[child].df);
        }
        frontier.retain(|&other| prog.idom(other) != Some(bb));
        prog[bb].df = frontier;
    }
}

fn insert_phis(prog: &mut Program) {
    let blocks = prog.blocks().len();
    // The last value that a block was in the list for and got a phi function for.
    let mut listed = vec![None; blocks];
    let mut has_phi = vec![None; blocks];
    let mut list = VecDeque::new();
    for value in prog.lvalues() {
        for def in &prog[value].defs {
            let Some(bb) = prog[def.insn].bb() else {
                continue;
            };
            if listed[bb.0 as usize].replace(value) != Some(value) {
                list.push_back(bb);
            }
        }
        while let Some(bb) = list.pop_front() {
            for at in 0..prog[bb].df.len() {
                let bb = prog[bb].df[at];
                if has_phi[bb.0 as usize].replace(value) == Some(value)
                    || !prog[bb].live_set.test(value.number())
                {
                    continue;
                }
                let ty = DataType::of_size(prog[value].reg.size.into());
                let phi = prog.new_insn(Op::Phi, ty);
                prog.insert_tail(bb, phi);
                prog.set_def(phi, 0, value);
                for s in 0..prog.func.cfg.incident_count(bb) {
                    prog.set_src(phi, s, value);
                }
                if listed[bb.0 as usize].replace(value) != Some(value) {
                    list.push_front(bb);
                }
            }
        }
    }
}

struct Rename<'p> {
    prog: &'p mut Program,
    root: BlockId,
    /// The current values of each register.
    values: Vec<Vec<ValueId>>,
}

/// A step of the walk through the dominator tree.
enum Step {
    Enter(BlockId),
    /// Forgets the values of these registers.
    Leave(Vec<ValueId>),
}

/// Replaces the registers with values that are only written once.
#[doc(alias = "RenamePass")]
fn rename(prog: &mut Program, root: BlockId) {
    let values = vec![Vec::new(); prog.lvalues().len()];
    let mut pass = Rename { prog, root, values };
    let mut steps = vec![Step::Enter(root)];
    while let Some(step) = steps.pop() {
        match step {
            Step::Enter(bb) => {
                steps.push(Step::Leave(pass.block(bb)));
                let children = pass.prog.func.dom_tree.outgoing(bb);
                steps.extend(children.rev().map(|(child, _)| Step::Enter(child)));
            }
            Step::Leave(registers) => {
                for register in registers {
                    pass.values[register.number() as usize].pop();
                }
            }
        }
    }
}

impl Rename<'_> {
    /// Renames everything in a block and returns the registers that it writes.
    #[doc(alias = "search")]
    fn block(&mut self, bb: BlockId) -> Vec<ValueId> {
        let mut written = Vec::new();
        let mut next = self.prog[bb].first();
        while let Some(insn) = next {
            if self.prog[insn].op != Op::Phi {
                for s in 0..self.prog[insn].src_values().count() {
                    self.rename_src(insn, s);
                }
            }
            for d in 0..self.prog[insn].def_values().count() {
                let Some(old) = self.prog[insn].def(d) else {
                    break;
                };
                let reg = &self.prog[old].reg;
                let (file, size, id) = (reg.file.native(), reg.size, reg.id());
                let new = self.prog.new_lvalue(file);
                self.prog.set_def(insn, d, new);
                self.prog[new].reg.size = size;
                self.prog[new].reg.set_id(id);
                self.values[old.number() as usize].push(new);
                if self.prog[insn].op != Op::Nop {
                    written.push(old);
                }
            }
            next = self.prog[insn].next();
        }
        let successors: Vec<_> = self.prog.func.cfg.outgoing(bb).collect();
        for (successor, _) in successors {
            let position = {
                let mut origins = self.prog.func.cfg.incident(successor);
                origins.position(|(origin, _)| origin == bb)
            };
            let Some(s) = position else {
                continue;
            };
            let mut next = self.prog[successor].phi();
            while let Some(phi) = next.filter(|&phi| self.prog[phi].op == Op::Phi) {
                self.rename_src(phi, s);
                next = self.prog[phi].next();
            }
        }
        written
    }

    fn rename_src(&mut self, insn: InsnId, s: usize) {
        let old = self.prog[insn].src(s);
        let Some(old) = old.filter(|&old| self.prog[old].is_lvalue()) else {
            return;
        };
        let values = self.values.get(old.number() as usize);
        let new = values.and_then(|values| values.last()).copied();
        let new = new.unwrap_or_else(|| self.undefined(old));
        self.prog.set_src(insn, s, new);
    }

    /// Makes a value for a register that is read before it is written.
    #[doc(alias = "mkUndefined")]
    fn undefined(&mut self, register: ValueId) -> ValueId {
        let value = self.prog.new_lvalue_like(register);
        let ty = DataType::of_size(self.prog[register].reg.size.into());
        let nop = self.prog.new_insn(Op::Nop, ty);
        self.prog.set_def(nop, 0, value);
        self.prog.insert_head(self.root, nop);
        value
    }
}
