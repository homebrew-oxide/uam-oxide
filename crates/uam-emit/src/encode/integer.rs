// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{CondCode, DataFile, DataType, Op, sub_op};

use super::Encoder;

/// Arithmetic with integers and bits.
impl Encoder<'_> {
    pub fn lop(&mut self) {
        let operation = match self.insn.op {
            Op::Or => 1,
            Op::Xor => 2,
            _ => 0,
        };
        if self.is_long_immediate(1) {
            self.op(0x0400_0000);
            self.reads_flags(0x39);
            self.invert(0x38, 1);
            self.invert(0x37, 0);
            self.field(0x35, 2, operation);
            self.writes_flags(0x34);
            self.long_immediate(1);
        } else {
            self.op_with([0x5c40_0000, 0x4c40_0000, 0x3840_0000], 1);
            self.predicate(0x30, None);
            self.writes_flags(0x2f);
            self.reads_flags(0x2b);
            self.field(0x29, 2, operation);
            self.invert(0x28, 1);
            self.invert(0x27, 0);
        }
        self.src0_and_def();
    }

    pub fn not(&mut self) {
        if self.is_long_immediate(0) {
            self.op(0x0560_0000);
            // The original takes the wrong operand.
            self.long_immediate(1);
        } else {
            self.op_with([0x5c40_0700, 0x4c40_0700, 0x3840_0700], 0);
            self.predicate(0x30, None);
        }
        self.gpr(0x08, None);
        self.def_gpr(0x00, 0);
    }

    pub fn iadd(&mut self) {
        if self.is_long_immediate(1) {
            self.op(0x1c00_0000);
            self.neg(0x38, 0);
            self.saturate(0x36);
            self.reads_flags(0x35);
            self.writes_flags(0x34);
            self.long_immediate(1);
        } else {
            self.op_with([0x5c10_0000, 0x4c10_0000, 0x3810_0000], 1);
            self.saturate(0x32);
            self.neg(0x31, 0);
            self.neg(0x30, 1);
            self.writes_flags(0x2f);
            self.reads_flags(0x2b);
        }
        if self.insn.op == Op::Sub {
            self.code ^= 1 << 0x30;
        }
        self.src0_and_def();
    }

    pub fn imul(&mut self) {
        let insn = self.insn;
        let is_high = insn.sub_op == sub_op::MUL_HIGH;
        if self.is_long_immediate(1) {
            self.op(0x1f00_0000);
            self.flag(0x37, insn.s_type.is_signed());
            self.flag(0x36, insn.d_type.is_signed());
            self.flag(0x35, is_high);
            self.writes_flags(0x34);
            self.long_immediate(1);
        } else {
            self.op_with([0x5c38_0000, 0x4c38_0000, 0x3838_0000], 1);
            self.writes_flags(0x2f);
            self.flag(0x29, insn.s_type.is_signed());
            self.flag(0x28, insn.d_type.is_signed());
            self.flag(0x27, is_high);
        }
        self.src0_and_def();
    }

    pub fn imad(&mut self) {
        self.op_with_two([0x5a00_0000, 0x4a00_0000, 0x3400_0000], 0x5200_0000);
        self.flag(0x36, self.insn.sub_op == sub_op::MUL_HIGH);
        self.flag(0x35, self.insn.s_type.is_signed());
        self.neg_product(0x34);
        self.neg(0x33, 2);
        self.saturate(0x32);
        self.reads_flags(0x31);
        self.flag(0x30, self.insn.d_type.is_signed());
        self.writes_flags(0x2f);
        self.src0_and_def();
    }

    pub fn iscadd(&mut self) {
        self.op_with([0x5c18_0000, 0x4c18_0000, 0x3818_0000], 2);
        self.neg(0x31, 0);
        self.neg(0x30, 2);
        self.writes_flags(0x2f);
        self.field(0x27, 5, self.immediate(1));
        self.src0_and_def();
    }

    pub fn xmad(&mut self) {
        let bits = self.insn.sub_op;
        let from_constant = self.file(2) == DataFile::MemoryConst;
        let has_constant = from_constant || self.file(1) == DataFile::MemoryConst;
        let has_immediate = !has_constant && self.file(1) == DataFile::Immediate;
        if from_constant {
            self.op(0x5100_0000);
            self.src_gpr(0x27, 1);
            self.constant(0x22, 2, 2);
        } else {
            if has_constant {
                self.op(0x4e00_0000);
                self.constant(0x22, 2, 1);
            } else if has_immediate {
                self.op(0x3600_0000);
                self.field(0x14, 16, self.immediate(1));
            } else {
                self.op(0x5b00_0000);
                self.src_gpr(0x14, 1);
            }
            self.src_gpr(0x27, 2);
            let shift_and_merge = bits & (sub_op::XMAD_PSL | sub_op::XMAD_MRG);
            self.field(
                if has_constant { 0x37 } else { 0x24 },
                2,
                shift_and_merge.into(),
            );
        }
        let mode = (bits & sub_op::XMAD_CMODE_MASK) >> sub_op::XMAD_CMODE_SHIFT;
        self.field(0x32, if has_constant { 2 } else { 3 }, mode.into());
        self.reads_flags(if has_constant { 0x36 } else { 0x26 });
        self.writes_flags(0x2f);
        self.src0_and_def();
        if self.insn.s_type.is_signed() {
            let halves = (bits & sub_op::XMAD_H1_MASK) >> sub_op::XMAD_H1_SHIFT;
            self.field(0x30, 2, halves.into());
        }
        self.flag(0x35, bits & sub_op::xmad_h1(0) != 0);
        if !has_immediate {
            let at = if has_constant { 0x34 } else { 0x23 };
            self.flag(at, bits & sub_op::xmad_h1(1) != 0);
        }
    }

    pub fn imnmx(&mut self) {
        self.op_with([0x5c20_0000, 0x4c20_0000, 0x3820_0000], 1);
        self.flag(0x30, self.insn.d_type.is_signed());
        self.writes_flags(0x2f);
        self.field(0x2b, 2, self.insn.sub_op.into());
        self.flag(0x2a, self.insn.op == Op::Max);
        self.predicate(0x27, None);
        self.src0_and_def();
    }

    /// The condition of a selection, where the third operand is compared with 0.
    pub fn select_condition(&self) -> CondCode {
        if self.mods(2).has_neg() {
            self.condition().reverse()
        } else {
            self.condition()
        }
    }

    pub fn icmp(&mut self) {
        self.op_with_two([0x5b40_0000, 0x4b40_0000, 0x3640_0000], 0x5340_0000);
        self.condition3(0x31, self.select_condition());
        self.flag(0x30, self.insn.s_type.is_signed());
        self.src0_and_def();
    }

    pub fn iset(&mut self) {
        self.op_with([0x5b50_0000, 0x4b50_0000, 0x3650_0000], 1);
        self.combine();
        self.condition3(0x31, self.condition());
        self.flag(0x30, self.insn.s_type.is_signed());
        self.writes_flags(0x2f);
        self.flag(0x2c, self.insn.d_type == DataType::F32);
        self.reads_flags(0x2b);
        self.src0_and_def();
    }

    pub fn isetp(&mut self) {
        self.op_with([0x5b60_0000, 0x4b60_0000, 0x3660_0000], 1);
        self.combine();
        self.condition3(0x31, self.condition());
        self.flag(0x30, self.insn.s_type.is_signed());
        self.reads_flags(0x2b);
        self.src_gpr(0x08, 0);
        self.def_predicates();
    }

    pub fn shl(&mut self) {
        self.op_with([0x5c48_0000, 0x4c48_0000, 0x3848_0000], 1);
        self.writes_flags(0x2f);
        self.reads_flags(0x2b);
        self.flag(0x27, self.insn.sub_op == sub_op::SHIFT_WRAP);
        self.src0_and_def();
    }

    pub fn shr(&mut self) {
        self.op_with([0x5c28_0000, 0x4c28_0000, 0x3828_0000], 1);
        self.flag(0x30, self.insn.d_type.is_signed());
        self.writes_flags(0x2f);
        self.reads_flags(0x2c);
        self.flag(0x27, self.insn.sub_op == sub_op::SHIFT_WRAP);
        self.src0_and_def();
    }

    /// A shift of two registers with 64 bits.
    pub fn shf(&mut self) {
        let is_left = self.insn.op == Op::Shl;
        let (gpr, imm) = if is_left {
            (0x5bf8_0000, 0x36f8_0000)
        } else {
            (0x5cf8_0000, 0x38f8_0000)
        };
        if self.file(1) == DataFile::Immediate {
            self.op(imm);
            self.short_immediate(1);
        } else {
            self.op(gpr);
            self.src_gpr(0x14, 1);
        }
        let ty = match self.insn.s_type {
            DataType::U64 => 2,
            DataType::S64 => 3,
            _ => 0,
        };
        self.flag(0x32, self.insn.sub_op & sub_op::SHIFT_WRAP != 0);
        self.reads_flags(0x31);
        self.flag(0x30, self.insn.sub_op & sub_op::SHIFT_HIGH != 0);
        self.writes_flags(0x2f);
        self.src_gpr(0x27, 2);
        self.field(0x25, 2, ty);
        self.src0_and_def();
    }

    pub fn popc(&mut self) {
        self.op_with([0x5c08_0000, 0x4c08_0000, 0x3808_0000], 0);
        self.invert(0x28, 0);
        self.def_gpr(0x00, 0);
    }

    pub fn bfi(&mut self) {
        self.op_with_two([0x5bf0_0000, 0x4bf0_0000, 0x36f0_0000], 0x53f0_0000);
        self.writes_flags(0x2f);
        self.src0_and_def();
    }

    pub fn bfe(&mut self) {
        self.op_with([0x5c00_0000, 0x4c00_0000, 0x3800_0000], 1);
        self.flag(0x30, self.insn.d_type.is_signed());
        self.writes_flags(0x2f);
        self.flag(0x28, self.insn.sub_op == sub_op::EXTBF_REV);
        self.src0_and_def();
    }

    pub fn flo(&mut self) {
        self.op_with([0x5c30_0000, 0x4c30_0000, 0x3830_0000], 0);
        self.flag(0x30, self.insn.d_type.is_signed());
        self.writes_flags(0x2f);
        self.flag(0x29, self.insn.sub_op == sub_op::BFIND_SAMT);
        self.invert(0x28, 0);
        self.def_gpr(0x00, 0);
    }
}
