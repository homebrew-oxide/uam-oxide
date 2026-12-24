// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_types::Stage;

use crate::{DataFile, DefRef, Extra, Insn, InsnId, Modifier, Op, Program, Src, Storage, ValueId};

/// Questions about values and instructions.
impl Program {
    /// The value that is written at a place.
    #[doc(alias = "ValueDef::get")]
    pub fn def_value(&self, def: DefRef) -> Option<ValueId> {
        self[def.insn].def(def.index as usize)
    }

    /// The file of a result, `Null` if there is none.
    pub fn def_file(&self, insn: InsnId, d: usize) -> DataFile {
        self[insn]
            .def(d)
            .map_or(DataFile::Null, |value| self[value].reg.file)
    }

    /// The file of an operand, `Null` if there is none.
    pub fn src_file(&self, insn: InsnId, s: usize) -> DataFile {
        self[insn]
            .src(s)
            .map_or(DataFile::Null, |value| self[value].reg.file)
    }

    /// The number of results without a gap, counting only those with a bit in the mask.
    pub fn def_count(&self, insn: InsnId, mask: u32) -> u32 {
        count(self[insn].def_values(), mask)
    }

    /// The number of operands without a gap, counting only those with a bit in the mask.
    pub fn src_count(&self, insn: InsnId, mask: u32) -> u32 {
        count(self[insn].src_values(), mask)
    }

    /// Like [`def_count`](Self::def_count), but only those in the file of the first one in the mask.
    #[doc(alias = "defCount")]
    pub fn def_count_in_file(&self, insn: InsnId, mask: u32) -> u32 {
        self.count_in_file(&self[insn].defs, mask)
    }

    /// Like [`src_count`](Self::src_count), but only those in the file of the first one in the mask.
    #[doc(alias = "srcCount")]
    pub fn src_count_in_file(&self, insn: InsnId, mask: u32) -> u32 {
        let values: Vec<_> = self[insn].srcs.iter().map(|src| src.value).collect();
        self.count_in_file(&values, mask)
    }

    fn count_in_file(&self, values: &[Option<ValueId>], mask: u32) -> u32 {
        let first = mask.trailing_zeros() as usize;
        let Some(Some(first)) = values.get(first) else {
            return 0;
        };
        let file = self[*first].reg.file;
        let values = values.iter().map_while(|value| *value).enumerate();
        values
            .filter(|&(i, value)| bit(mask, i) && self[value].reg.file == file)
            .count() as u32
    }

    /// The only instruction that writes a value in SSA form.
    #[doc(alias = "getUniqueInsn")]
    pub fn unique_insn(&self, value: ValueId) -> Option<InsnId> {
        let defs = &self[value].defs;
        let own = defs.iter().find(|&&def| self.def_value(def) == Some(value));
        own.filter(|_| self[value].join != value)
            .or(defs.first())
            .map(|def| def.insn)
    }

    /// The value of an operand if it is constant, with its modifiers applied. Looks through moves.
    #[doc(alias = "getImmediate")]
    pub fn src_immediate(&self, mut insn: InsnId, mut s: usize) -> Option<Storage> {
        let ty = self[insn].s_type;
        let mut mods = Modifier::NONE;
        loop {
            let src = self[insn].srcs.get(s)?;
            if !src.mods.is_none() {
                if self[insn].s_type != ty {
                    return None;
                }
                mods *= src.mods;
            }
            let value = src.value?;
            if self[value].is_imm() {
                let mut imm = Storage {
                    ty,
                    ..self[value].reg
                };
                mods.apply_to(&mut imm);
                return Some(imm);
            }
            insn = self
                .unique_insn(value)
                .filter(|&def| self[def].op == Op::Mov)?;
            s = 0;
        }
    }

    /// Whether two values are in places that overlap.
    #[doc(alias = "interfers")]
    pub fn interferes(&self, a: ValueId, b: ValueId) -> bool {
        let (a, b) = (&self[a], &self[b]);
        if a.reg.file != b.reg.file || a.reg.file_index != b.reg.file_index || a.is_imm() {
            return false;
        }
        let start = |value: &crate::Value| {
            let join = self[value.join].reg;
            if value.is_symbol() {
                join.u32()
            } else {
                join.u32().wrapping_mul(value.reg.size.min(4).into())
            }
        };
        let (start_a, start_b) = (start(a), start(b));
        if start_a < start_b {
            start_a.wrapping_add(a.reg.size.into()) > start_b
        } else if start_a > start_b {
            start_b.wrapping_add(b.reg.size.into()) > start_a
        } else {
            true
        }
    }

    /// Whether two values are in the same place or are the same number. With `strict` two
    /// registers have to be the same value.
    #[doc(alias = "equals")]
    pub fn value_equals(&self, a: ValueId, b: ValueId, strict: bool) -> bool {
        let (value_a, value_b) = (&self[a], &self[b]);
        let (reg_a, reg_b) = (&value_a.reg, &value_b.reg);
        if a.is_lvalue() {
            if strict {
                return a == b;
            }
            return reg_a.file == reg_b.file
                && reg_a.file_index == reg_b.file_index
                && reg_a.size == reg_b.size
                && reg_a.id() == reg_b.id();
        }
        if value_a.is_imm() {
            return value_b.is_imm() && reg_a.u64() == reg_b.u64();
        }
        reg_a.file == reg_b.file
            && reg_a.file_index == reg_b.file_index
            && value_a.base == value_b.base
            && if reg_a.file == DataFile::SystemValue {
                reg_a.u64() == reg_b.u64()
            } else {
                reg_a.offset() == reg_b.offset()
            }
    }

    /// Whether an instruction writes a predicate or the flags.
    #[doc(alias = "writesPredicate")]
    pub fn writes_predicate(&self, insn: InsnId) -> bool {
        let mut files = self[insn].def_values().map(|value| self[value].reg.file);
        files.any(|file| matches!(file, DataFile::Predicate | DataFile::Flags))
    }

    /// Whether `b` does not read what `a` writes.
    #[doc(alias = "canCommuteDefSrc")]
    pub fn can_commute_def_src(&self, a: InsnId, b: InsnId) -> bool {
        let (a, b) = (&self[a], &self[b]);
        !a.def_values()
            .any(|def| b.src_values().any(|src| self.interferes(def, src)))
    }

    /// Whether two instructions do not write the same.
    #[doc(alias = "canCommuteDefDef")]
    pub fn can_commute_def_def(&self, a: InsnId, b: InsnId) -> bool {
        let (a, b) = (&self[a], &self[b]);
        !a.def_values()
            .any(|def| b.def_values().any(|other| self.interferes(def, other)))
    }

    #[doc(alias = "isCommutationLegal")]
    pub fn is_commutation_legal(&self, a: InsnId, b: InsnId) -> bool {
        self.can_commute_def_def(a, b)
            && self.can_commute_def_src(a, b)
            && self.can_commute_def_src(b, a)
    }

    /// Whether an instruction does nothing after the register allocation.
    #[doc(alias = "isNop")]
    pub fn is_nop(&self, insn: InsnId) -> bool {
        let insn = &self[insn];
        if matches!(insn.op, Op::Phi | Op::Split | Op::Merge | Op::Constraint) {
            return true;
        }
        if insn.terminator || insn.join || insn.op == Op::Atom {
            return false;
        }
        if !insn.fixed && insn.op == Op::Nop {
            return true;
        }
        let Some(def) = insn.def(0) else {
            return false;
        };
        let rep = self[def].join;
        if self[rep].reg.id() < 0 {
            return true;
        }
        let same = |value, s| {
            insn.src(s)
                .is_some_and(|src| self.value_equals(value, src, false))
        };
        match insn.op {
            Op::Mov => same(def, 0),
            Op::Union => same(def, 0) && same(rep, 1),
            _ => false,
        }
    }

    /// Whether nothing uses what an instruction does.
    #[doc(alias = "isDead")]
    pub fn is_dead(&self, insn: InsnId) -> bool {
        let insn = &self[insn];
        !matches!(
            insn.op,
            Op::Store
                | Op::Export
                | Op::Atom
                | Op::Sustb
                | Op::Sustp
                | Op::Suredp
                | Op::Suredb
                | Op::Wrsv
        ) && !insn
            .def_values()
            .any(|def| self[def].ref_count() != 0 || self[def].reg.id() >= 0)
            && !insn.terminator
            && !insn.op.is_flow()
            && !insn.fixed
    }

    /// Whether two instructions do the same with their operands.
    #[doc(alias = "isActionEqual")]
    pub fn is_action_equal(&self, a: InsnId, b: InsnId) -> bool {
        let (a, b) = (&self[a], &self[b]);
        if a.op != b.op || a.d_type != b.d_type || a.s_type != b.s_type || a.cc != b.cc {
            return false;
        }
        let same = if a.op.is_tex_insn() {
            tex_part(a) == tex_part(b)
        } else if a.op.is_cmp() {
            a.cmp() == b.cmp()
        } else if a.op.is_flow() || a.op == Op::Phi && a.bb != b.bb {
            false
        } else {
            a.ipa == b.ipa
                && a.lanes == b.lanes
                && a.per_patch == b.per_patch
                && a.post_factor == b.post_factor
        };
        same && a.sub_op == b.sub_op
            && a.saturate == b.saturate
            && a.rnd == b.rnd
            && a.ftz == b.ftz
            && a.dnz == b.dnz
            && a.cache == b.cache
            && a.mask == b.mask
    }

    /// Whether two instructions give the same result.
    #[doc(alias = "isResultEqual")]
    pub fn is_result_equal(&self, a: InsnId, b: InsnId) -> bool {
        if self[a].def(0).is_none() && self[a].op != Op::Discard || !self.is_action_equal(a, b) {
            return false;
        }
        let (insn_a, insn_b) = (&self[a], &self[b]);
        if insn_a.pred_src != insn_b.pred_src {
            return false;
        }
        let same_defs = insn_a.def_values().count() == insn_b.def_values().count()
            && insn_a
                .def_values()
                .zip(insn_b.def_values())
                .all(|(a, b)| self.value_equals(a, b, false));
        let same_src = |(a, b): (&Src, &Src)| {
            a.mods == b.mods
                && matches!((a.value, b.value), (Some(a), Some(b)) if self.value_equals(a, b, true))
        };
        let count = insn_a.src_values().count();
        if !same_defs
            || count != insn_b.src_values().count()
            || !insn_a.srcs[..count].iter().zip(&insn_b.srcs).all(same_src)
        {
            return false;
        }
        if !matches!(insn_a.op, Op::Load | Op::Vfetch | Op::Atom) {
            return true;
        }
        match self.src_file(a, 0) {
            DataFile::MemoryConst | DataFile::ShaderInput => true,
            DataFile::ShaderOutput => self.stage == Stage::TessEval,
            _ => false,
        }
    }
}

fn tex_part(insn: &Insn) -> Option<&crate::Tex> {
    match &insn.extra {
        Extra::Tex(tex) => Some(&tex.tex),
        _ => None,
    }
}

fn bit(mask: u32, i: usize) -> bool {
    i < 32 && mask >> i & 1 != 0
}

fn count(values: impl Iterator<Item = ValueId>, mask: u32) -> u32 {
    values.enumerate().filter(|&(i, _)| bit(mask, i)).count() as u32
}
