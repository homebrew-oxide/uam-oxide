// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{DataFile, Op, RoundMode, SysVal};

use super::{Encoder, log2_size};
use crate::latency::reads_clock;

/// Moves and conversions.
impl Encoder<'_> {
    pub fn mov(&mut self) {
        let from = self.file(0);
        let to_predicate = self.prog.def_file(self.id, 0) == DataFile::Predicate;
        match from {
            DataFile::Immediate => {
                self.op(0x0100_0000);
                self.long_immediate(0);
                self.field(0x0c, 4, self.insn.lanes.into());
            }
            DataFile::Gpr if to_predicate => {
                self.op(0x5b6a_0000);
                self.gpr(0x08, None);
                self.src_gpr(0x14, 0);
            }
            DataFile::Gpr => {
                self.op(0x5c98_0000);
                self.src_gpr(0x14, 0);
            }
            DataFile::MemoryConst => {
                self.op(0x4c98_0000);
                self.constant(0x22, 2, 0);
            }
            DataFile::Predicate => {
                self.op(0x5088_0000);
                self.src_predicate(0x0c, 0);
                self.predicate(0x1d, None);
                self.predicate(0x27, None);
            }
            _ => self.is_valid = false,
        }
        if to_predicate {
            self.predicate(0x27, None);
            self.def_predicate(0x03, 0);
            self.predicate(0x00, None);
            return;
        }
        if !matches!(from, DataFile::Immediate | DataFile::Predicate) {
            self.field(0x27, 4, self.insn.lanes.into());
        }
        self.def_gpr(0x00, 0);
    }

    #[doc(alias = "emitS2R")]
    #[doc(alias = "emitCS2R")]
    pub fn rdsv(&mut self) {
        self.op(if reads_clock(self.prog, self.id) {
            0x50c8_0000
        } else {
            0xf0c8_0000
        });
        let value = self.joined(self.insn.src(0));
        let (sv, index) = value.map_or((SysVal::Undefined, 0), |value| value.reg.sv());
        let number = match sv {
            SysVal::VertexCount => 0x10,
            SysVal::InvocationId => 0x11,
            SysVal::ThreadKill => 0x13,
            SysVal::InvocationInfo => 0x1d,
            SysVal::CombinedTid => 0x20,
            SysVal::Tid => 0x21 + index,
            SysVal::CtaId => 0x25 + index,
            SysVal::LaneMaskEq => 0x38,
            SysVal::LaneMaskLt => 0x39,
            SysVal::LaneMaskLe => 0x3a,
            SysVal::LaneMaskGt => 0x3b,
            SysVal::LaneMaskGe => 0x3c,
            SysVal::Clock => 0x50 + index,
            _ => 0x00,
        };
        self.field(0x14, 8, number as u32);
        self.def_gpr(0x00, 0);
    }

    /// The rounding mode, from the operation if it rounds.
    fn rounding(&self) -> RoundMode {
        match self.insn.op {
            Op::Floor => RoundMode::M,
            Op::Ceil => RoundMode::P,
            Op::Trunc => RoundMode::Z,
            _ => self.insn.rnd,
        }
    }

    fn rounds_to_integer(&self) -> bool {
        use RoundMode::{Mi, Ni, Pi, Zi};
        matches!(self.insn.rnd, Ni | Mi | Zi | Pi)
    }

    /// The parts that all conversions have.
    fn conversion(&mut self) {
        let insn = self.insn;
        self.flag(0x31, insn.op == Op::Abs || self.mods(0).has_abs());
        self.writes_flags(0x2f);
        self.flag(0x2d, insn.op == Op::Neg || self.mods(0).has_neg());
        self.field(0x0a, 2, log2_size(insn.s_type));
        self.field(0x08, 2, log2_size(insn.d_type));
        self.def_gpr(0x00, 0);
    }

    pub fn f2f(&mut self) {
        let is_rounding = matches!(self.insn.op, Op::Floor | Op::Ceil | Op::Trunc);
        self.op_with([0x5ca8_0000, 0x4ca8_0000, 0x38a8_0000], 0);
        self.conversion();
        self.flag(0x32, self.insn.op == Op::Sat || self.insn.saturate);
        self.denormals(0x2c, 1);
        self.field(0x29, 1, self.insn.sub_op.into());
        self.round(0x27, self.rounding());
        self.flag(0x2a, is_rounding || self.rounds_to_integer());
    }

    pub fn f2i(&mut self) {
        let is_rounding = matches!(self.insn.op, Op::Floor | Op::Ceil | Op::Trunc);
        self.op_with([0x5cb0_0000, 0x4cb0_0000, 0x38b0_0000], 0);
        self.conversion();
        self.denormals(0x2c, 1);
        self.round(0x27, self.rounding());
        self.flag(0x2a, !is_rounding && self.rounds_to_integer());
        self.flag(0x0c, self.insn.d_type.is_signed());
    }

    pub fn i2f(&mut self) {
        self.op_with([0x5cb8_0000, 0x4cb8_0000, 0x38b8_0000], 0);
        self.conversion();
        self.field(0x29, 2, self.insn.sub_op.into());
        self.round(0x27, self.rounding());
        self.flag(0x0d, self.insn.s_type.is_signed());
    }

    pub fn i2i(&mut self) {
        self.op_with([0x5ce0_0000, 0x4ce0_0000, 0x38e0_0000], 0);
        self.conversion();
        self.saturate(0x32);
        self.field(0x29, 2, self.insn.sub_op.into());
        self.flag(0x0d, self.insn.s_type.is_signed());
        self.flag(0x0c, self.insn.d_type.is_signed());
    }

    pub fn sel(&mut self) {
        self.op_with([0x5ca0_0000, 0x4ca0_0000, 0x38a0_0000], 1);
        self.invert(0x2a, 2);
        self.src_predicate(0x27, 2);
        self.src0_and_def();
    }

    pub fn shfl(&mut self) {
        self.op(0xef10_0000);
        let mut immediates = 0;
        if self.file(1) == DataFile::Immediate {
            self.field(0x14, 5, self.immediate(1));
            immediates |= 1;
        } else {
            self.src_gpr(0x14, 1);
        }
        if self.file(2) == DataFile::Immediate {
            self.field(0x22, 13, self.immediate(2));
            immediates |= 2;
        } else {
            self.src_gpr(0x27, 2);
        }
        self.def_predicate(0x30, 1);
        self.field(0x1e, 2, self.insn.sub_op.into());
        self.field(0x1c, 2, immediates);
        self.src0_and_def();
    }
}
