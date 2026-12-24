// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! What only becomes possible or necessary in SSA form.

use uam_nv50::{
    Builder, DataFile, DataType, InsnId, Modifier, Op, OpClass, Program, ValueId, sub_op,
};
use uam_types::Stage;

use crate::build::Build;

const F32: DataType = DataType::F32;
const U32: DataType = DataType::U32;

struct Legalizer<'p> {
    prog: &'p mut Program,
    bld: Builder,
}

impl Build for Legalizer<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

/// Replaces the instructions in SSA form that the hardware does not have.
#[doc(alias = "NVC0LegalizeSSA")]
#[doc(alias = "GM107LegalizeSSA")]
pub fn legalize_ssa(prog: &mut Program) {
    let mut pass = Legalizer {
        prog,
        bld: Builder::default(),
    };
    for bb in pass.prog.func.cfg.dfs(true) {
        let mut next = pass.prog[bb].entry();
        while let Some(insn) = next {
            next = pass.prog[insn].next();
            pass.visit(insn);
        }
        let mut next = pass.prog[bb].entry();
        while let Some(insn) = next {
            next = pass.prog[insn].next();
            match pass.prog[insn].op {
                Op::Pfetch => pass.fetch_from_register(insn),
                Op::Load => pass.move_constant(insn),
                _ => {}
            }
        }
    }
}

impl Legalizer<'_> {
    fn visit(&mut self, insn: InsnId) {
        let has_ftz = self.prog.stage != Stage::Compute;
        let i = &mut self.prog[insn];
        let (d_type, s_type) = (i.d_type, i.s_type);
        let is_number = matches!(
            i.op.class(),
            OpClass::Arith | OpClass::Compare | OpClass::Convert
        );
        i.ftz |= has_ftz && s_type == F32 && is_number && !i.dnz;
        let is_wide_int = s_type.size() == 8 && s_type != DataType::F64;
        match self.prog[insn].op {
            Op::Div | Op::Mod if s_type != F32 => self.divide(insn),
            Op::Rcp | Op::Rsq if d_type == DataType::F64 => self.reciprocal(insn),
            Op::Txl | Op::Txf => self.level_zero(insn),
            Op::Shr | Op::Shl if s_type.size() == 8 => self.shift(insn),
            Op::Set | Op::SetAnd | Op::SetOr | Op::SetXor if is_wide_int => self.compare(insn),
            _ => {}
        }
    }

    /// Divides integers as numbers of the type `f32`.
    #[doc(alias = "handleDIV")]
    fn divide(&mut self, insn: InsnId) {
        self.prog.int_divmod = true;
        self.bld.set_position(self.prog, insn, false);
        let i = &self.prog[insn];
        let (ty, def, a, b) = (i.d_type, i.def(0), i.src(0), i.src(1));
        if i.op == Op::Mod {
            let quotient = self.bld.ssa(self.prog, ty.size(), DataFile::Gpr);
            let cvt = self.quotient([ty.to_signed(), ty], quotient, a, b);
            self.prog[cvt].src_mut(0).mods = Modifier::NEG;
            self.op3(Op::Fma, ty, def, quotient, b, a);
        } else {
            self.quotient([ty; 2], def, a, b);
        }
        self.prog.delete_insn(insn);
    }

    /// Divides and returns the conversion of the result.
    #[doc(alias = "emulateIDIVMOD")]
    fn quotient(
        &mut self,
        [d_type, s_type]: [DataType; 2],
        dst: impl Into<Option<ValueId>>,
        a: Option<ValueId>,
        b: Option<ValueId>,
    ) -> InsnId {
        let [quotient, divisor] = [self.scratch(), self.scratch()];
        self.cvt(F32, quotient, s_type, a);
        self.cvt(F32, divisor, s_type, b);
        self.op1(Op::Rcp, F32, divisor, divisor);
        self.op2(Op::Mul, F32, quotient, quotient, divisor);
        let trunc = self.op1(Op::Trunc, d_type, dst, quotient);
        self.prog[trunc].s_type = F32;
        trunc
    }

    /// The hardware only takes and returns the upper half.
    #[doc(alias = "handleRCPRSQ")]
    fn reciprocal(&mut self, insn: InsnId) {
        let i = &self.prog[insn];
        let (Some(value), def) = (i.src(0), i.def(0)) else {
            return;
        };
        self.bld.set_position(self.prog, insn, false);
        let ([_, high], _) = self.bld.mk_split(self.prog, 4, value);
        self.prog.fp64 = true;
        self.prog.fp64_rcprsq = true;
        let low_result = self.load_imm(0);
        let high_result = self.ssa();
        self.prog.set_src(insn, 0, high);
        self.prog.set_def(insn, 0, high_result);
        self.prog[insn].set_type(F32, F32);
        self.prog[insn].sub_op = sub_op::RCPRSQ_64H;
        self.bld.set_position(self.prog, insn, true);
        self.op2(Op::Merge, DataType::U64, def, low_result, high_result);
    }

    /// Leaves out the level when it is 0.
    #[doc(alias = "handleTEXLOD")]
    fn level_zero(&mut self, insn: InsnId) {
        let tex = self.tex(insn);
        if tex.level_zero {
            return;
        }
        let level = tex.target.arg_count() + usize::from(tex.r_indirect_src >= 0);
        let value = self.prog.src_immediate(insn, level);
        if !value.is_some_and(|value| value.is_integer(0)) {
            return;
        }
        if self.prog[insn].op == Op::Txl {
            self.prog[insn].op = Op::Tex;
        }
        self.tex(insn).level_zero = true;
        self.prog.move_sources(insn, level + 1, -1);
    }

    /// Shifts 64 bits with one instruction for each half.
    #[doc(alias = "handleShift")]
    fn shift(&mut self, insn: InsnId) {
        let i = &self.prog[insn];
        let (op, s_type, def) = (i.op, i.s_type, i.def(0));
        let (Some(value), amount) = (i.src(0), i.src(1)) else {
            return;
        };
        self.bld.set_position(self.prog, insn, false);
        let (parts, _) = self.bld.mk_split(self.prog, 4, value);
        let other = self.prog.new_insn(op, U32);
        self.prog.insert_after(insn, other);
        self.prog[other].s_type = s_type;
        self.prog[insn].d_type = U32;
        let high_result = self.ssa();
        self.prog.set_def(other, 0, high_result);
        let low_result = self.ssa();
        self.prog.set_def(insn, 0, low_result);
        self.bld.set_position(self.prog, other, true);
        // The half at the end that is filled with zeros and the one that gets bits of the other.
        let (outer, inner) = if op == Op::Shr {
            self.prog[other].sub_op |= sub_op::SHIFT_HIGH;
            (other, insn)
        } else {
            (insn, other)
        };
        let zero = self.prog.new_imm_u32(0);
        self.prog.set_src(outer, 0, zero);
        self.prog.set_src(outer, 1, amount);
        self.prog
            .set_src(outer, 2, parts[usize::from(op == Op::Shr)]);
        self.prog.set_src(inner, 0, parts[0]);
        self.prog.set_src(inner, 1, amount);
        self.prog.set_src(inner, 2, parts[1]);
        self.op2(Op::Merge, DataType::U64, def, low_result, high_result);
    }

    /// Compares the upper halves with the carry of the lower ones.
    #[doc(alias = "handleSET")]
    fn compare(&mut self, insn: InsnId) {
        let i = &self.prog[insn];
        let half = if i.s_type == DataType::S64 {
            DataType::S32
        } else {
            U32
        };
        let (Some(a), Some(b)) = (i.src(0), i.src(1)) else {
            return;
        };
        self.bld.set_position(self.prog, insn, false);
        let (a, _) = self.bld.mk_split(self.prog, 4, a);
        let (b, _) = self.bld.mk_split(self.prog, 4, b);
        let sub = self.op2(Op::Sub, half, None, a[0], b[0]);
        let carry = self.ssa_in(DataFile::Flags);
        self.prog.set_flags_def(sub, 0, carry);
        let last = self.prog[insn].srcs().len();
        self.prog.set_flags_src(insn, last, carry);
        self.prog.set_src(insn, 0, a[1]);
        self.prog.set_src(insn, 1, b[1]);
        self.prog[insn].s_type = half;
    }

    /// The number of a vertex has to be in a register.
    #[doc(alias = "handlePFETCH")]
    fn fetch_from_register(&mut self, insn: InsnId) {
        let i = &self.prog[insn];
        let (vertex, offset) = (i.src(0), i.src(1));
        if self.prog.src_file(insn, 0) == DataFile::Gpr && offset.is_none() {
            return;
        }
        self.bld.set_position(self.prog, insn, false);
        let sum = if offset.is_some() {
            self.ssa_op2(Op::Add, U32, vertex, offset)
        } else {
            self.ssa_op1(Op::Mov, U32, vertex)
        };
        self.prog.set_src(insn, 0, sum);
        self.prog.set_src(insn, 1, None);
    }

    #[doc(alias = "handleLOAD")]
    fn move_constant(&mut self, insn: InsnId) {
        let load = &self.prog[insn];
        if self.prog.src_file(insn, 0) == DataFile::MemoryConst
            && load.indirect(0, 0).is_none()
            && load.d_type.size() == 4
        {
            self.prog[insn].op = Op::Mov;
        }
    }
}
