// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::fmt;

use crate::graph::{EdgeKind, NodeId};
use crate::{BitSet, InsnId, Op, Program};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

impl NodeId for BlockId {
    fn from_index(index: usize) -> Self {
        Self(index as u32)
    }

    fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "B{}", self.0)
    }
}

impl fmt::Debug for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[doc(alias = "BasicBlock")]
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub live_set: BitSet,
    pub def_set: BitSet,
    pub bin_pos: u32,
    pub bin_size: u32,
    pub join_at: Option<InsnId>,
    pub explicit_cont: bool,
    /// The dominance frontier.
    #[doc(alias = "getDF")]
    pub df: Vec<BlockId>,
    pub(crate) phi: Option<InsnId>,
    pub(crate) entry: Option<InsnId>,
    pub(crate) exit: Option<InsnId>,
    pub(crate) num_insns: u32,
}

impl Block {
    /// The first instruction that is not a phi function.
    #[doc(alias = "getEntry")]
    pub fn entry(&self) -> Option<InsnId> {
        self.entry
    }

    /// The first phi function.
    #[doc(alias = "getPhi")]
    pub fn phi(&self) -> Option<InsnId> {
        self.phi
    }

    #[doc(alias = "getFirst")]
    pub fn first(&self) -> Option<InsnId> {
        self.phi.or(self.entry)
    }

    /// The last instruction.
    #[doc(alias = "getExit")]
    pub fn exit(&self) -> Option<InsnId> {
        self.exit
    }

    #[doc(alias = "getInsnCount")]
    pub fn insn_count(&self) -> u32 {
        self.num_insns
    }
}

/// Instructions in blocks.
impl Program {
    /// The instructions of a block. A loop that changes the block has to get the next instruction
    /// from [`Insn::next`](crate::Insn::next) instead.
    pub fn block_insns(&self, bb: BlockId) -> impl Iterator<Item = InsnId> + '_ {
        std::iter::successors(self[bb].first(), |&insn| self[insn].next)
    }

    #[doc(alias = "isTerminated")]
    pub fn is_terminated(&self, bb: BlockId) -> bool {
        self[bb].exit.is_some_and(|exit| self[exit].terminator)
    }

    fn insert_only(&mut self, bb: BlockId, insn: InsnId) {
        let is_phi = self[insn].op == Op::Phi;
        let block = &mut self[bb];
        if is_phi {
            block.phi = Some(insn);
        } else {
            block.entry = Some(insn);
        }
        block.exit = Some(insn);
        block.num_insns += 1;
        self[insn].bb = Some(bb);
    }

    pub fn insert_head(&mut self, bb: BlockId, insn: InsnId) {
        let Block {
            phi, entry, exit, ..
        } = self[bb];
        if self[insn].op == Op::Phi {
            match phi.or(entry) {
                Some(first) => self.insert_before(first, insn),
                None => self.insert_only(bb, insn),
            }
        } else {
            match (entry, exit) {
                (Some(entry), _) => self.insert_before(entry, insn),
                (None, Some(exit)) => self.insert_after(exit, insn),
                (None, None) => self.insert_only(bb, insn),
            }
        }
    }

    pub fn insert_tail(&mut self, bb: BlockId, insn: InsnId) {
        let Block { entry, exit, .. } = self[bb];
        match (entry, exit) {
            (Some(entry), _) if self[insn].op == Op::Phi => self.insert_before(entry, insn),
            (_, Some(exit)) => self.insert_after(exit, insn),
            _ => self.insert_only(bb, insn),
        }
    }

    /// Puts `insn` in front of `at`, which is in a block.
    pub fn insert_before(&mut self, at: InsnId, insn: InsnId) {
        let bb = self.block_of(at);
        let is_phi = self[insn].op == Op::Phi;
        let block = &mut self[bb];
        if block.entry == Some(at) {
            if is_phi {
                block.phi.get_or_insert(insn);
            } else {
                block.entry = Some(insn);
            }
        } else if block.phi == Some(at) {
            block.phi = Some(insn);
        }
        block.num_insns += 1;
        let prev = self[at].prev.replace(insn);
        if let Some(prev) = prev {
            self[prev].next = Some(insn);
        }
        let inserted = &mut self[insn];
        inserted.next = Some(at);
        inserted.prev = prev;
        inserted.bb = Some(bb);
    }

    /// Puts `insn` behind `at`, which is in a block.
    pub fn insert_after(&mut self, at: InsnId, insn: InsnId) {
        let bb = self.block_of(at);
        let first_behind_phi = self[at].op == Op::Phi && self[insn].op != Op::Phi;
        let block = &mut self[bb];
        if block.exit == Some(at) {
            block.exit = Some(insn);
        }
        if first_behind_phi {
            block.entry = Some(insn);
        }
        block.num_insns += 1;
        let next = self[at].next.replace(insn);
        if let Some(next) = next {
            self[next].prev = Some(insn);
        }
        let inserted = &mut self[insn];
        inserted.prev = Some(at);
        inserted.next = next;
        inserted.bb = Some(bb);
    }

    /// Takes an instruction out of its block. It still exists and can be inserted again.
    #[doc(alias = "BasicBlock::remove")]
    pub fn remove(&mut self, insn: InsnId) {
        let bb = self.block_of(insn);
        let removed = &mut self[insn];
        removed.bb = None;
        let (next, prev) = (removed.next.take(), removed.prev.take());
        let is_phi = |insn: &InsnId| self[*insn].op == Op::Phi;
        let next_phi = next.filter(is_phi);
        let prev_entry = prev.filter(|prev| !is_phi(prev));
        if let Some(prev) = prev {
            self[prev].next = next;
        }
        if let Some(next) = next {
            self[next].prev = prev;
        }
        let block = &mut self[bb];
        if next.is_none() {
            block.exit = prev;
        }
        if block.entry == Some(insn) {
            block.entry = next.or(prev_entry);
        }
        if block.phi == Some(insn) {
            block.phi = next_phi;
        }
        block.num_insns -= 1;
    }

    /// Swaps two instructions that stand side by side.
    pub fn permute_adjacent(&mut self, a: InsnId, b: InsnId) {
        let (a, b) = if self[a].next == Some(b) {
            (a, b)
        } else {
            (b, a)
        };
        let bb = self.block_of(a);
        let block = &mut self[bb];
        if block.exit == Some(b) {
            block.exit = Some(a);
        }
        if block.entry == Some(a) {
            block.entry = Some(b);
        }
        let (prev, next) = (self[a].prev, self[b].next);
        self[b].prev = prev;
        self[a].next = next;
        self[b].next = Some(a);
        self[a].prev = Some(b);
        if let Some(prev) = prev {
            self[prev].next = Some(b);
        }
        if let Some(next) = next {
            self[next].prev = Some(a);
        }
    }

    /// Moves `insn` and everything behind it to a new block, which also gets the outgoing edges.
    /// With `attach` the old block leads to the new one.
    pub fn split_before(&mut self, bb: BlockId, insn: Option<InsnId>, attach: bool) -> BlockId {
        let new = self.new_block();
        self[new].join_at = self[bb].join_at.take();
        self[new].entry = insn;
        if let Some(insn) = insn {
            self[bb].exit = self[insn].prev.take();
        }
        match self[bb].exit {
            Some(exit) => self[exit].next = None,
            None => self[bb].entry = None,
        }
        let cfg = &mut self.func.cfg;
        loop {
            let Some((target, kind)) = cfg.outgoing(bb).next_back() else {
                break;
            };
            cfg.attach(new, target, kind);
            cfg.detach(bb, target);
        }
        let mut moved = insn;
        while let Some(insn) = moved {
            self[bb].num_insns -= 1;
            self[new].num_insns += 1;
            self[new].exit = Some(insn);
            self[insn].bb = Some(new);
            moved = self[insn].next;
        }
        if attach {
            self.func.cfg.attach(bb, new, EdgeKind::Tree);
        }
        new
    }

    /// Like [`split_before`](Self::split_before) with the instruction behind `insn`.
    pub fn split_after(&mut self, bb: BlockId, insn: Option<InsnId>, attach: bool) -> BlockId {
        let next = insn.and_then(|insn| self[insn].next);
        self.split_before(bb, next, attach)
    }

    /// The closest block that every way to this one goes through.
    pub fn idom(&self, bb: BlockId) -> Option<BlockId> {
        self.func.dom_tree.parent(bb)
    }

    pub fn dominated_by(&self, bb: BlockId, by: BlockId) -> bool {
        std::iter::successors(Some(bb), |&bb| self.idom(bb)).any(|bb| bb == by)
    }

    /// Whether a block starts an `if` without other jumps: 1 with an `if` only, 2 if the second
    /// way ends in a cross or back edge, 3 with an `else`, 0 if not.
    #[doc(alias = "initiatesSimpleConditional")]
    pub fn initiates_simple_conditional(&self, bb: BlockId) -> u32 {
        let cfg = &self.func.cfg;
        let mut out = cfg.outgoing(bb).map(|edge| edge.0);
        let (Some(a), Some(b), None) = (out.next(), out.next(), out.next()) else {
            return 0;
        };
        let behind_a = cfg.outgoing(a).next();
        let behind_b = cfg.outgoing(b).next();
        if matches!(behind_b, Some((_, EdgeKind::Cross | EdgeKind::Back))) {
            return 2;
        }
        if cfg.outgoing_count(b) != 1 {
            return 0;
        }
        let target_b = behind_b.map(|edge| edge.0);
        if target_b == Some(a) {
            return 1;
        }
        if cfg.outgoing_count(a) == 1 && behind_a.map(|edge| edge.0) == target_b {
            3
        } else {
            0
        }
    }
}
