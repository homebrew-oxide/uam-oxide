// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{DataFile, DataType, Op, interp, sub_op};

use super::Encoder;

/// Loads, stores, atomic operations, inputs and outputs.
impl Encoder<'_> {
    #[doc(alias = "emitLDSTs")]
    fn access_size(&mut self, at: u32) {
        let ty = self.insn.d_type;
        let bits = match ty.size() {
            1 => u32::from(ty.is_signed()),
            2 => 2 + u32::from(ty.is_signed()),
            4 => 4,
            8 => 5,
            16 => 6,
            _ => 0,
        };
        self.field(at, 3, bits);
    }

    #[doc(alias = "emitLDSTc")]
    pub fn cache_mode(&mut self, at: u32) {
        self.field(at, 2, self.insn.cache as u32);
    }

    /// Whether the address has 64 bits. There has to be a register for it.
    fn wide_address(&mut self, at: u32) {
        match self.indirect(0, 0) {
            Some(address) => self.flag(at, address.reg.size == 8),
            None => self.is_valid = false,
        }
    }

    pub fn ldc(&mut self) {
        self.op(0xef90_0000);
        self.access_size(0x30);
        self.field(0x2c, 2, self.insn.sub_op.into());
        self.gpr(0x08, self.indirect(0, 0));
        self.constant(0x24, 0, 0);
        self.def_gpr(0x00, 0);
    }

    pub fn ldl(&mut self) {
        self.op(0xef40_0000);
        self.cache_mode(0x2c);
        self.memory();
        self.def_gpr(0x00, 0);
    }

    pub fn lds(&mut self) {
        self.op(0xef48_0000);
        self.memory();
        self.def_gpr(0x00, 0);
    }

    pub fn ldg(&mut self) {
        self.op(0xeed0_0000);
        self.cache_mode(0x2e);
        self.wide_address(0x2d);
        self.memory();
        self.def_gpr(0x00, 0);
    }

    pub fn stl(&mut self) {
        self.op(0xef50_0000);
        self.cache_mode(0x2c);
        self.memory();
        self.src_gpr(0x00, 1);
    }

    pub fn sts(&mut self) {
        self.op(0xef58_0000);
        self.memory();
        self.src_gpr(0x00, 1);
    }

    pub fn stg(&mut self) {
        self.op(0xeed8_0000);
        self.cache_mode(0x2e);
        self.wide_address(0x2d);
        self.memory();
        self.src_gpr(0x00, 1);
    }

    fn memory(&mut self) {
        self.access_size(0x30);
        self.address(0x14, 24, 0, 0);
    }

    pub fn atomic(&mut self) {
        if self.file(0) == DataFile::MemoryShared {
            self.atoms();
        } else if self.insn.def(0).is_none() && self.insn.sub_op < sub_op::ATOM_CAS {
            self.red();
        } else {
            self.atom();
        }
    }

    /// The operation of an atomic instruction that is not a comparison.
    pub fn atomic_operation(&self) -> u32 {
        if self.insn.sub_op == sub_op::ATOM_EXCH {
            8
        } else {
            self.insn.sub_op.into()
        }
    }

    pub fn atomic_type(&self) -> u32 {
        match self.insn.d_type {
            DataType::S32 => 1,
            DataType::U64 => 2,
            DataType::F32 => 3,
            DataType::B128 => 4,
            DataType::S64 => 5,
            _ => 0,
        }
    }

    fn atom(&mut self) {
        if self.insn.sub_op == sub_op::ATOM_CAS {
            self.op(0xee00_0000);
            self.field(0x34, 4, 15);
            self.flag(0x31, self.insn.d_type == DataType::U64);
        } else {
            self.op(0xed00_0000);
            self.field(0x34, 4, self.atomic_operation());
            self.field(0x31, 3, self.atomic_type());
        }
        self.wide_address(0x30);
        self.src_gpr(0x14, 1);
        self.address(0x1c, 20, 0, 0);
        self.def_gpr(0x00, 0);
    }

    fn atoms(&mut self) {
        if self.insn.sub_op == sub_op::ATOM_CAS {
            self.op(0xee00_0000);
            self.flag(0x34, self.insn.d_type == DataType::U64);
            self.field(0x34, 4, 4);
        } else {
            let ty = match self.insn.d_type {
                DataType::S32 => 1,
                DataType::U64 => 2,
                DataType::S64 => 3,
                _ => 0,
            };
            self.op(0xec00_0000);
            self.field(0x1c, 3, ty);
            self.field(0x34, 4, self.atomic_operation());
        }
        self.src_gpr(0x14, 1);
        self.address(0x1e, 22, 2, 0);
        self.def_gpr(0x00, 0);
    }

    fn red(&mut self) {
        self.op(0xebf8_0000);
        self.wide_address(0x30);
        self.field(0x17, 3, self.insn.sub_op.into());
        self.field(0x14, 3, self.atomic_type());
        self.address(0x1c, 20, 0, 0);
        self.src_gpr(0x00, 1);
    }

    pub fn cctl(&mut self) {
        let width = if self.file(0) == DataFile::MemoryGlobal {
            self.op(0xef60_0000);
            30
        } else {
            self.op(0xef80_0000);
            22
        };
        self.wide_address(0x34);
        self.address(0x16, width, 2, 0);
        self.field(0x00, 4, self.insn.sub_op.into());
    }

    fn reads_output(&mut self, at: u32) {
        self.flag(at, self.file(0) == DataFile::ShaderOutput);
    }

    /// The number of registers of the result.
    fn def_words(&mut self) {
        let def = self.insn.def(0).map(|def| self.prog[def].reg.size);
        let words = u32::from(def.unwrap_or(0)) / 4;
        self.field(0x2f, 2, words.wrapping_sub(1));
    }

    pub fn ald(&mut self) {
        self.op(0xefd8_0000);
        self.def_words();
        self.gpr(0x27, self.indirect(0, 1));
        self.reads_output(0x20);
        self.flag(0x1f, self.insn.per_patch);
        self.address(0x14, 10, 0, 0);
        self.def_gpr(0x00, 0);
    }

    pub fn ast(&mut self) {
        self.op(0xeff0_0000);
        self.field(0x2f, 2, (self.insn.d_type.size() / 4).wrapping_sub(1));
        self.gpr(0x27, self.indirect(0, 1));
        self.flag(0x1f, self.insn.per_patch);
        self.address(0x14, 10, 0, 0);
        self.src_gpr(0x00, 1);
    }

    pub fn isberd(&mut self) {
        self.op(0xefd0_0000);
        self.src0_and_def();
    }

    pub fn al2p(&mut self) {
        self.op(0xefa0_0000);
        self.def_words();
        self.predicate(0x2c, None);
        self.reads_output(0x20);
        self.address(0x14, 11, 0, 0);
        self.def_gpr(0x00, 0);
    }

    pub fn ipa(&mut self) {
        let sample = match self.insn.sample_mode() {
            interp::CENTROID => 1,
            interp::OFFSET => 2,
            _ => 0,
        };
        self.op(0xe000_0000);
        self.field(0x36, 2, self.insn.interp_mode().into());
        self.field(0x34, 2, sample);
        self.saturate(0x33);
        self.field(0x2f, 3, 7);
        self.address(0x1c, 10, 0, 0);
        self.flag(0x26, self.code >> 8 & 0xff != 0xff);
        self.def_gpr(0x00, 0);
        let offset = if self.insn.op == Op::Pinterp {
            self.src_gpr(0x14, 1);
            2
        } else {
            self.gpr(0x14, None);
            1
        };
        if self.insn.sample_mode() == interp::OFFSET {
            self.src_gpr(0x27, offset);
        } else {
            self.gpr(0x27, None);
        }
    }

    pub fn pixld(&mut self) {
        self.op(0xefe8_0000);
        self.predicate(0x2d, None);
        self.field(0x1f, 3, self.insn.sub_op.into());
        self.src0_and_def();
    }
}
