// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! What runs behind the folding of constants.

use std::ops::ControlFlow;

use uam_nv50::{Builder, DataFile, DataType, InsnId, Modifier, Op, Program, ValueId, sub_op};

use super::unique_origin;
use crate::build::Build;

const U32: DataType = DataType::U32;

struct Late<'p> {
    prog: &'p mut Program,
    bld: Builder,
}

impl Build for Late<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

impl<'p> Late<'p> {
    fn new(prog: &'p mut Program) -> Self {
        Self {
            prog,
            bld: Builder::default(),
        }
    }
}

/// Uses the instructions that shift and add, and those that multiply 16 bits.
#[doc(alias = "LateAlgebraicOpt")]
pub(super) fn simplify(prog: &mut Program) {
    Late::new(prog).visit_insns(|pass, insn| {
        match pass.prog[insn].op {
            Op::Add => shift_and_add(pass.prog, insn),
            Op::Mul | Op::Mad | Op::Fma => pass.multiply(insn),
            _ => {}
        }
        ControlFlow::Continue(())
    });
}

#[doc(alias = "handleADD")]
#[doc(alias = "tryADDToSHLADD")]
fn shift_and_add(prog: &mut Program, add: InsnId) {
    if (0..2).any(|s| prog.src_file(add, s) != DataFile::Gpr) {
        return;
    }
    let insn = &prog[add];
    if insn.saturate || insn.uses_flags() || insn.d_type.size() == 8 || insn.d_type.is_float() {
        return;
    }
    let shifted = |s| unique_origin(prog, add, s).filter(|&shl| prog[shl].op == Op::Shl);
    let (s, shl) = match (shifted(0), shifted(1)) {
        (Some(shl), _) => (0, shl),
        (None, Some(shl)) => (1, shl),
        _ => return,
    };
    let shift = &prog[shl];
    if shift.bb() != insn.bb()
        || shift.uses_flags()
        || shift.sub_op != 0
        || !shift.src_ref(0).mods.is_none()
    {
        return;
    }
    let Some(amount) = prog.src_immediate(shl, 1) else {
        return;
    };
    let value = prog[shl].src(0);
    let (own, other) = (*prog[add].src_ref(s), *prog[add].src_ref(1 - s));
    prog[add].op = Op::Shladd;
    prog.set_src_ref(add, 2, other);
    prog.set_src(add, 0, value);
    prog[add].src_mut(0).mods = own.mods;
    let amount = prog.new_imm_u32(amount.u32());
    prog.set_src(add, 1, amount);
    prog[add].src_mut(1).mods = Modifier::NONE;
}

impl Late<'_> {
    /// Multiplies integers in three steps.
    #[doc(alias = "handleMULMAD")]
    fn multiply(&mut self, insn: InsnId) {
        let mul = &self.prog[insn];
        if mul.d_type.is_float()
            || mul.d_type.size() != 4
            || mul.sub_op != 0
            || mul.uses_flags()
            || mul.flags_def >= 0
        {
            return;
        }
        let (a, b, addend) = (mul.src(0), mul.src(1), mul.src(2));
        let (cc, predicate) = (mul.cc, mul.predicate());
        let addend = if mul.op == Op::Mul {
            Some(self.imm(0))
        } else {
            addend
        };
        self.bld.set_position(self.prog, insn, false);
        let [low, cross] = [self.ssa(), self.ssa()];
        let first = self.op3(Op::Xmad, U32, low, b, a, addend);
        self.prog.set_predicate(first, cc, predicate);
        let second = self.op3(Op::Xmad, U32, cross, b, a, 0);
        self.prog.set_predicate(second, cc, predicate);
        self.prog[second].sub_op = sub_op::XMAD_MRG | sub_op::xmad_h1(1);
        self.prog.set_predicate(insn, cc, None);
        self.prog[insn].op = Op::Xmad;
        self.prog.set_src(insn, 0, b);
        self.prog.set_src(insn, 1, cross);
        self.prog.set_src(insn, 2, low);
        self.prog[insn].sub_op =
            sub_op::XMAD_PSL | sub_op::XMAD_CBCC | sub_op::xmad_h1(0) | sub_op::xmad_h1(1);
        self.prog.set_predicate(insn, cc, predicate);
    }

    fn halves(&mut self, value: Option<ValueId>, zero: ValueId) -> [Option<ValueId>; 2] {
        match value {
            Some(value) if self.prog[value].reg.size == 8 => {
                let (halves, _) = self.bld.mk_split(self.prog, 4, value);
                halves.map(Some)
            }
            _ => [value, Some(zero)],
        }
    }

    #[doc(alias = "split64MulMad")]
    fn split_wide(&mut self, insn: InsnId, ty: DataType) {
        self.bld.set_position(self.prog, insn, true);
        let srcs = [0, 1, 2].map(|s| self.prog[insn].src(s));
        let has_addend = self.prog[insn].op == Op::Mad;
        let zero = self.imm(0);
        let carry = self.ssa_in(DataFile::Flags);
        let a = self.halves(srcs[0], zero);
        let b = self.halves(srcs[1], zero);
        let addend = has_addend.then(|| self.halves(srcs[2], zero));
        let high = self.ssa();
        if let Some(addend) = addend {
            self.op3(Op::Mad, ty, high, a[1], b[0], addend[1]);
        } else {
            self.op2(Op::Mul, ty, high, a[1], b[0]);
        }
        let high = self.ssa_op3(Op::Mad, ty, a[0], b[1], high);
        let dst = [self.ssa(), self.ssa()];
        if let Some(addend) = addend {
            let low = self.op3(Op::Mad, ty, dst[0], a[0], b[0], addend[0]);
            self.prog.set_flags_def(low, 1, carry);
        } else {
            self.op2(Op::Mul, ty, dst[0], a[0], b[0]);
        }
        let last = self.op3(Op::Mad, ty, dst[1], a[0], b[0], high);
        self.prog[last].sub_op = sub_op::MUL_HIGH;
        if has_addend {
            self.prog.set_flags_src(last, 3, carry);
        }
        let (result, ty) = (self.prog[insn].def(0), self.prog[insn].d_type);
        self.op2(Op::Merge, ty, result, dst[0], dst[1]);
        self.prog.delete_insn(insn);
    }
}

#[doc(alias = "Split64BitOpPreRA")]
pub(super) fn split_wide_multiplications(prog: &mut Program) {
    Late::new(prog).visit_insns(|pass, insn| {
        let ty = match pass.prog[insn].d_type {
            DataType::U64 => DataType::U32,
            DataType::S64 => DataType::S32,
            _ => return ControlFlow::Continue(()),
        };
        if matches!(pass.prog[insn].op, Op::Mad | Op::Mul) {
            pass.split_wide(insn, ty);
        }
        ControlFlow::Continue(())
    });
}
