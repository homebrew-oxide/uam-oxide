// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{DataType, Op};

use super::Encoder;

/// Bits that are toggled if the second operand is subtracted.
const SUB: u64 = 1 << 0x2d;
const SUB_LONG: u64 = 1 << 0x33;

/// Arithmetic with floating point numbers.
impl Encoder<'_> {
    pub fn dadd(&mut self) {
        self.op_with([0x5c70_0000, 0x4c70_0000, 0x3870_0000], 1);
        self.abs(0x31, 1);
        self.neg(0x30, 0);
        self.writes_flags(0x2f);
        self.abs(0x2e, 0);
        self.neg(0x2d, 1);
        if self.insn.op == Op::Sub {
            self.code ^= SUB;
        }
        self.src0_and_def();
    }

    pub fn dmul(&mut self) {
        self.op_with([0x5c80_0000, 0x4c80_0000, 0x3880_0000], 1);
        self.neg_product(0x30);
        self.writes_flags(0x2f);
        self.round(0x27, self.insn.rnd);
        self.src0_and_def();
    }

    pub fn dfma(&mut self) {
        self.op_with_two([0x5b70_0000, 0x4b70_0000, 0x3670_0000], 0x5370_0000);
        self.round(0x32, self.insn.rnd);
        self.neg(0x31, 2);
        self.neg_product(0x30);
        self.writes_flags(0x2f);
        self.src0_and_def();
    }

    pub fn dmnmx(&mut self) {
        self.op_with([0x5c50_0000, 0x4c50_0000, 0x3850_0000], 1);
        self.min_max();
    }

    pub fn fmnmx(&mut self) {
        self.op_with([0x5c60_0000, 0x4c60_0000, 0x3860_0000], 1);
        self.denormals(0x2c, 1);
        self.min_max();
    }

    fn min_max(&mut self) {
        self.abs(0x31, 1);
        self.neg(0x30, 0);
        self.writes_flags(0x2f);
        self.abs(0x2e, 0);
        self.neg(0x2d, 1);
        self.flag(0x2a, self.insn.op == Op::Max);
        self.predicate(0x27, None);
        self.src0_and_def();
    }

    pub fn dset(&mut self) {
        self.op_with([0x5900_0000, 0x4900_0000, 0x3200_0000], 1);
        self.set();
    }

    pub fn fset(&mut self) {
        self.op_with([0x5800_0000, 0x4800_0000, 0x3000_0000], 1);
        self.denormals(0x37, 1);
        self.set();
    }

    fn set(&mut self) {
        self.combine();
        self.abs(0x36, 0);
        self.neg(0x35, 1);
        self.flag(0x34, self.insn.d_type == DataType::F32);
        self.condition4(0x30, self.condition());
        self.writes_flags(0x2f);
        self.abs(0x2c, 1);
        self.neg(0x2b, 0);
        self.src0_and_def();
    }

    pub fn dsetp(&mut self) {
        self.op_with([0x5b80_0000, 0x4b80_0000, 0x3680_0000], 1);
        self.setp();
    }

    pub fn fsetp(&mut self) {
        self.op_with([0x5bb0_0000, 0x4bb0_0000, 0x36b0_0000], 1);
        self.denormals(0x2f, 1);
        self.setp();
    }

    fn setp(&mut self) {
        self.combine();
        self.condition4(0x30, self.condition());
        self.abs(0x2c, 1);
        self.neg(0x2b, 0);
        self.src_gpr(0x08, 0);
        self.abs(0x07, 0);
        self.neg(0x06, 1);
        self.def_predicates();
    }

    pub fn fadd(&mut self) {
        let is_sub = self.insn.op == Op::Sub;
        if self.is_long_immediate(1) {
            self.op(0x0800_0000);
            self.abs(0x39, 1);
            self.neg(0x38, 0);
            self.denormals(0x37, 1);
            self.abs(0x36, 0);
            self.neg(0x35, 1);
            self.writes_flags(0x34);
            self.long_immediate(1);
            if is_sub {
                self.code ^= SUB_LONG;
            }
        } else {
            self.op_with([0x5c58_0000, 0x4c58_0000, 0x3858_0000], 1);
            self.saturate(0x32);
            self.abs(0x31, 1);
            self.neg(0x30, 0);
            self.writes_flags(0x2f);
            self.abs(0x2e, 0);
            self.neg(0x2d, 1);
            self.denormals(0x2c, 1);
            if is_sub {
                self.code ^= SUB;
            }
        }
        self.src0_and_def();
    }

    pub fn fmul(&mut self) {
        if self.is_long_immediate(1) {
            self.op(0x1e00_0000);
            self.saturate(0x37);
            self.denormals(0x35, 2);
            self.writes_flags(0x34);
            self.long_immediate(1);
            // This is the sign of the immediate.
            if self.mods(0).has_neg() != self.mods(1).has_neg() {
                self.code ^= SUB_LONG;
            }
        } else {
            self.op_with([0x5c68_0000, 0x4c68_0000, 0x3868_0000], 1);
            self.saturate(0x32);
            self.neg_product(0x30);
            self.writes_flags(0x2f);
            self.denormals(0x2c, 2);
            self.post_factor(0x29);
            self.round(0x27, self.insn.rnd);
        }
        self.src0_and_def();
    }

    /// The power of two that the product is multiplied with.
    #[doc(alias = "emitPDIV")]
    fn post_factor(&mut self, at: u32) {
        let factor = i32::from(self.insn.post_factor);
        let bits = if factor > 0 { 7 - factor } else { -factor };
        self.field(at, 3, bits as u32);
    }

    pub fn ffma(&mut self) {
        if self.file(2) == uam_nv50::DataFile::Gpr && self.is_long_immediate(1) {
            // The third operand is in the register of the result.
            self.op(0x0c00_0000);
            self.long_immediate(1);
            self.neg(0x39, 2);
            self.neg_product(0x38);
            self.saturate(0x37);
            self.writes_flags(0x34);
        } else {
            self.op_with_two([0x5980_0000, 0x4980_0000, 0x3280_0000], 0x5180_0000);
            self.round(0x33, self.insn.rnd);
            self.saturate(0x32);
            self.neg(0x31, 2);
            self.neg_product(0x30);
            self.writes_flags(0x2f);
        }
        self.denormals(0x35, 2);
        self.src0_and_def();
    }

    pub fn mufu(&mut self) {
        let sub_op = u32::from(self.insn.sub_op);
        let function = match self.insn.op {
            Op::Cos => 0,
            Op::Sin => 1,
            Op::Ex2 => 2,
            Op::Lg2 => 3,
            Op::Rcp => 4 + 2 * sub_op,
            Op::Rsq => 5 + 2 * sub_op,
            _ => 8,
        };
        self.op(0x5080_0000);
        self.saturate(0x32);
        self.neg(0x30, 0);
        self.abs(0x2e, 0);
        self.field(0x14, 4, function);
        self.src0_and_def();
    }

    pub fn rro(&mut self) {
        self.op_with([0x5c90_0000, 0x4c90_0000, 0x3890_0000], 0);
        self.abs(0x31, 0);
        self.neg(0x2d, 0);
        self.flag(0x27, self.insn.op == Op::Preex2);
        self.def_gpr(0x00, 0);
    }

    pub fn fcmp(&mut self) {
        self.op_with_two([0x5ba0_0000, 0x4ba0_0000, 0x36a0_0000], 0x53a0_0000);
        self.condition4(0x30, self.select_condition());
        self.denormals(0x2f, 1);
        self.src0_and_def();
    }

    pub fn fswzadd(&mut self) {
        self.op(0x50f8_0000);
        self.writes_flags(0x2f);
        self.denormals(0x2c, 1);
        self.round(0x27, self.insn.rnd);
        self.field(0x26, 1, self.insn.lanes.into());
        self.field(0x1c, 8, self.insn.sub_op.into());
        if self.insn.pred_src == 1 {
            self.gpr(0x14, None);
        } else {
            self.src_gpr(0x14, 1);
        }
        self.src0_and_def();
    }
}
