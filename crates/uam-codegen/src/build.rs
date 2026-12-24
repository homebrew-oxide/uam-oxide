// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::ops::ControlFlow;

use uam_nv50::{Builder, CondCode, DataFile, DataType, InsnId, Op, Program, SysVal, Tex, ValueId};

/// An operand of a new instruction. Numbers become immediates.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arg {
    Value(Option<ValueId>),
    Imm(u32),
    ImmF32(f32),
}

impl From<ValueId> for Arg {
    fn from(value: ValueId) -> Self {
        Self::Value(Some(value))
    }
}

impl From<Option<ValueId>> for Arg {
    fn from(value: Option<ValueId>) -> Self {
        Self::Value(value)
    }
}

impl From<u32> for Arg {
    fn from(value: u32) -> Self {
        Self::Imm(value)
    }
}

impl From<f32> for Arg {
    fn from(value: f32) -> Self {
        Self::ImmF32(value)
    }
}

/// Short forms of the functions of [`Builder`] for everything that has a program and a builder.
pub(crate) trait Build {
    fn parts(&mut self) -> (&mut Program, &mut Builder);

    /// Visits the instructions of all blocks except for the phi functions. A break skips the rest
    /// of a block.
    fn visit_insns(&mut self, mut visit: impl FnMut(&mut Self, InsnId) -> ControlFlow<()>) {
        for bb in self.parts().0.func.cfg.dfs(true) {
            let mut next = self.parts().0[bb].entry();
            while let Some(insn) = next {
                next = self.parts().0[insn].next();
                if visit(self, insn).is_break() {
                    break;
                }
            }
        }
    }

    /// What a texture or surface instruction reads.
    fn tex(&mut self, insn: InsnId) -> &mut Tex {
        let tex = self.parts().0[insn].tex_mut();
        &mut tex.expect("the instruction was made for a texture").tex
    }

    /// Makes a register that is not in SSA form.
    fn scratch(&mut self) -> ValueId {
        let (prog, bld) = self.parts();
        bld.scratch(prog, 4, DataFile::Gpr)
    }

    fn ssa(&mut self) -> ValueId {
        let (prog, bld) = self.parts();
        bld.ssa_gpr(prog)
    }

    /// Makes a register of 64 bits.
    fn ssa_wide(&mut self) -> ValueId {
        let (prog, bld) = self.parts();
        bld.ssa(prog, 8, DataFile::Gpr)
    }

    fn ssa_in(&mut self, file: DataFile) -> ValueId {
        let (prog, bld) = self.parts();
        bld.ssa(prog, 1, file)
    }

    fn arg(&mut self, arg: impl Into<Arg>) -> Option<ValueId> {
        let (prog, bld) = self.parts();
        match arg.into() {
            Arg::Value(value) => value,
            Arg::Imm(value) => Some(bld.mk_imm(prog, value)),
            Arg::ImmF32(value) => Some(bld.mk_imm_f32(prog, value)),
        }
    }

    fn imm(&mut self, value: u32) -> ValueId {
        let (prog, bld) = self.parts();
        bld.mk_imm(prog, value)
    }

    fn load_imm(&mut self, value: u32) -> ValueId {
        let (prog, bld) = self.parts();
        bld.load_imm(prog, None, value)
    }

    fn load_imm_f32(&mut self, value: f32) -> ValueId {
        let (prog, bld) = self.parts();
        bld.load_imm_f32(prog, None, value)
    }

    fn sysval(&mut self, sv: SysVal, index: u32) -> ValueId {
        let (prog, bld) = self.parts();
        bld.mk_sysval(prog, sv, index)
    }

    /// Makes an instruction without operands and results.
    fn op0(&mut self, op: Op) -> InsnId {
        let (prog, bld) = self.parts();
        bld.mk_op(prog, op, DataType::None, None)
    }

    fn op1(
        &mut self,
        op: Op,
        ty: DataType,
        dst: impl Into<Option<ValueId>>,
        a: impl Into<Arg>,
    ) -> InsnId {
        let a = self.arg(a);
        let (prog, bld) = self.parts();
        bld.mk_op1(prog, op, ty, dst, a)
    }

    fn op2(
        &mut self,
        op: Op,
        ty: DataType,
        dst: impl Into<Option<ValueId>>,
        a: impl Into<Arg>,
        b: impl Into<Arg>,
    ) -> InsnId {
        let (a, b) = (self.arg(a), self.arg(b));
        let (prog, bld) = self.parts();
        bld.mk_op2(prog, op, ty, dst, a, b)
    }

    fn op3(
        &mut self,
        op: Op,
        ty: DataType,
        dst: impl Into<Option<ValueId>>,
        a: impl Into<Arg>,
        b: impl Into<Arg>,
        c: impl Into<Arg>,
    ) -> InsnId {
        let (a, b, c) = (self.arg(a), self.arg(b), self.arg(c));
        let (prog, bld) = self.parts();
        bld.mk_op3(prog, op, ty, dst, a, b, c)
    }

    /// Like [`op1`](Self::op1) with a new register in SSA form as the result.
    fn ssa_op1(&mut self, op: Op, ty: DataType, a: impl Into<Arg>) -> ValueId {
        let dst = self.ssa();
        self.op1(op, ty, dst, a);
        dst
    }

    fn ssa_op2(&mut self, op: Op, ty: DataType, a: impl Into<Arg>, b: impl Into<Arg>) -> ValueId {
        let dst = self.ssa();
        self.op2(op, ty, dst, a, b);
        dst
    }

    fn ssa_op3(
        &mut self,
        op: Op,
        ty: DataType,
        a: impl Into<Arg>,
        b: impl Into<Arg>,
        c: impl Into<Arg>,
    ) -> ValueId {
        let dst = self.ssa();
        self.op3(op, ty, dst, a, b, c);
        dst
    }

    fn mov(&mut self, dst: impl Into<Option<ValueId>>, src: impl Into<Arg>) -> InsnId {
        self.op1(Op::Mov, DataType::U32, dst, src)
    }

    fn cvt(
        &mut self,
        d_type: DataType,
        dst: impl Into<Option<ValueId>>,
        s_type: DataType,
        src: impl Into<Arg>,
    ) -> InsnId {
        let insn = self.op1(Op::Cvt, d_type, dst, src);
        self.parts().0[insn].s_type = s_type;
        insn
    }

    /// Compares two operands.
    fn set(
        &mut self,
        cc: CondCode,
        [d_type, s_type]: [DataType; 2],
        dst: ValueId,
        a: impl Into<Arg>,
        b: impl Into<Arg>,
    ) -> InsnId {
        let (a, b) = (self.arg(a), self.arg(b));
        let (prog, bld) = self.parts();
        bld.mk_cmp(prog, Op::Set, cc, d_type, dst, s_type, a, b, None)
    }
}
