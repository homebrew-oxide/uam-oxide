// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! What is left to replace once the registers are known.

use uam_nv50::{
    BlockId, DataFile, EdgeKind, FlowTarget, InsnId, Modifier, Op, Program, ValueId, sub_op,
};
use uam_types::Stage;

struct PostRa<'p> {
    prog: &'p mut Program,
    /// The register that is always 0.
    zero: ValueId,
    /// The predicate that is always true.
    truth: ValueId,
    carry: ValueId,
}

/// Replaces the instructions behind the register allocation that the hardware does not have.
#[doc(alias = "NVC0LegalizePostRA")]
pub fn legalize_post_ra(prog: &mut Program) {
    let mut register = |file, id| {
        let value = prog.new_lvalue(file);
        prog[value].reg.set_id(id);
        value
    };
    let zero = register(DataFile::Gpr, 255);
    let truth = register(DataFile::Predicate, 7);
    let carry = register(DataFile::Flags, 0);
    let mut pass = PostRa {
        prog,
        zero,
        truth,
        carry,
    };
    for bb in pass.prog.func.cfg.dfs(true) {
        pass.block(bb);
    }
}

impl PostRa<'_> {
    fn block(&mut self, bb: BlockId) {
        let mut next = self.prog[bb].first();
        while let Some(insn) = next {
            next = self.prog[insn].next();
            let op = self.prog[insn].op;
            let sub = self.prog[insn].sub_op;
            if matches!(op, Op::Emit | Op::Restart) {
                if crate::def_uses(self.prog, insn, 0) == 0 {
                    self.prog.set_def(insn, 0, None);
                }
                if self.prog.src_file(insn, 0) == DataFile::Immediate {
                    self.prog.set_src(insn, 0, self.zero);
                }
                self.replace_zeros(insn);
            } else if self.prog.is_nop(insn)
                || op == Op::Bar && sub == sub_op::BAR_SYNC && self.prog.stage != Stage::Compute
            {
                self.prog.remove(insn);
            } else if op == Op::Load && sub == sub_op::LDC_IS {
                self.split_offset(insn);
            } else {
                let i = &self.prog[insn];
                if i.s_type.size() == 8 || i.d_type.size() == 8 {
                    let carry = Some(self.carry);
                    let high = self.prog.split_64bit_op_post_ra(insn, self.zero, carry);
                    next = high.or(next);
                }
                if matches!(self.prog[insn].op, Op::Sat | Op::Neg | Op::Abs) {
                    self.add_zero(insn);
                }
                if op != Op::Pfetch {
                    self.replace_zeros(insn);
                }
            }
        }
        if self.prog[bb].entry().is_some() && !self.continue_with_branch(bb) {
            self.propagate_join(bb);
        }
    }

    /// Moves what does not fit into the offset to the number of the constant buffer.
    fn split_offset(&mut self, load: InsnId) {
        if let Some(symbol) = self.prog[load].src(0) {
            let reg = &mut self.prog[symbol].reg;
            let offset = reg.offset();
            if offset.unsigned_abs() >= 0x10000 {
                reg.file_index = reg.file_index.wrapping_add((offset >> 16) as i8);
            }
            reg.set_offset((offset as i16).into());
        }
    }

    #[doc(alias = "replaceZero")]
    fn replace_zeros(&mut self, insn: InsnId) {
        let op = self.prog[insn].op;
        let mut s = 0;
        while let Some(src) = self.prog[insn].src(s) {
            let is_zero = self.prog[src].reg.u64() == 0;
            if self.prog[src].is_imm() && !(op == Op::Shladd && s == 1) {
                if op == Op::Selp && s == 2 {
                    self.prog.set_src(insn, s, self.truth);
                    if is_zero {
                        let src = self.prog[insn].src_mut(s);
                        src.mods = src.mods ^ Modifier::NOT;
                    }
                } else if is_zero {
                    self.prog.set_src(insn, s, self.zero);
                }
            }
            s += 1;
        }
    }

    /// Ends a loop with a branch if nothing else continues it.
    #[doc(alias = "tryReplaceContWithBra")]
    fn continue_with_branch(&mut self, bb: BlockId) -> bool {
        let Some(entry) = self.prog[bb].entry() else {
            return false;
        };
        let cfg = &self.prog.func.cfg;
        if cfg.incident_count(bb) != 2 || self.prog[entry].op != Op::Precont {
            return false;
        }
        let back = cfg.incident(bb).find(|edge| edge.1 == EdgeKind::Back);
        let Some(exit) = back.and_then(|(bb, _)| self.prog[bb].exit()) else {
            return false;
        };
        if self.prog[exit].op != Op::Cont || self.prog[exit].predicate().is_some() {
            return false;
        }
        self.prog[exit].op = Op::Bra;
        self.prog.remove(entry);
        true
    }

    /// Joins at the end of the blocks in front instead of at the start of this one.
    #[doc(alias = "propagateJoin")]
    fn propagate_join(&mut self, bb: BlockId) {
        let is_join = |&entry: &InsnId| {
            let entry = &self.prog[entry];
            entry.op == Op::Join && entry.flow().is_some_and(|flow| !flow.limit)
        };
        let Some(entry) = self.prog[bb].entry().filter(is_join) else {
            return;
        };
        let incident: Vec<_> = self.prog.func.cfg.incident(bb).map(|edge| edge.0).collect();
        for from in incident {
            let Some(exit) = self.prog[from].exit() else {
                let join = self.prog.new_flow(Op::Join, FlowTarget::Block(bb));
                self.prog.insert_tail(from, join);
                continue;
            };
            if self.prog[exit].op == Op::Bra {
                self.prog[exit].op = Op::Join;
                if let Some(flow) = self.prog[exit].flow_mut() {
                    flow.limit = true;
                }
            }
        }
        self.prog.remove(entry);
    }

    /// Applies a modifier with an addition, which is faster than a conversion.
    #[doc(alias = "replaceCvt")]
    fn add_zero(&mut self, insn: InsnId) {
        let file = self.prog.src_file(insn, 0);
        let i = &mut self.prog[insn];
        let is_float = i.s_type.is_float();
        if !is_float && i.s_type.size() != 4
            || i.s_type != i.d_type
            || !matches!(file, DataFile::Gpr | DataFile::MemoryConst)
        {
            return;
        }
        let mods = i.src_ref(0).mods;
        let (zero_mods, mods) = match i.op {
            Op::Abs if is_float && mods.is_none() => (Modifier::NONE, Modifier::ABS),
            Op::Neg if is_float && mods == Modifier::ABS => (Modifier::NEG, Modifier::NEG_ABS),
            Op::Neg if is_float && mods.is_none() => (Modifier::NEG, Modifier::NEG),
            Op::Neg if mods.is_none() => (Modifier::NONE, Modifier::NEG),
            Op::Sat if is_float || !mods.has_abs() => {
                i.saturate = true;
                (Modifier::NONE, mods)
            }
            _ => return,
        };
        i.op = Op::Add;
        self.prog.move_sources(insn, 0, 1);
        self.prog.set_src(insn, 0, self.zero);
        self.prog[insn].src_mut(0).mods = zero_mods;
        self.prog[insn].src_mut(1).mods = mods;
    }
}
