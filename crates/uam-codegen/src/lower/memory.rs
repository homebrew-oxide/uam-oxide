// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Inputs, constant buffers and storage buffers.

use uam_nv50::{DataFile, DataType, InsnId, Op, ValueId, sub_op};
use uam_types::Stage;

use super::Lowering;
use crate::build::Build;

const U32: DataType = DataType::U32;
const U64: DataType = DataType::U64;

impl Lowering<'_> {
    /// Loads from the constant buffer of the driver. The type of the symbol only shows up in the
    /// text of the program.
    pub(super) fn load_aux(
        &mut self,
        [ty, symbol_ty]: [DataType; 2],
        offset: u32,
        address: Option<ValueId>,
    ) -> ValueId {
        let slot = self.prog.driver.io.aux_cb_slot as i8;
        let file = DataFile::MemoryConst;
        let bld = &mut self.bld;
        let symbol = bld.mk_symbol(self.prog, file, slot, symbol_ty, offset);
        bld.mk_loadv(self.prog, ty, symbol, address)
    }

    fn shift_index(&mut self, index: Option<ValueId>, shift: u32) -> Option<ValueId> {
        let bytes = index.map(|_| self.scratch());
        if bytes.is_some() {
            self.op2(Op::Shl, U32, bytes, index, shift);
        }
        bytes
    }

    /// The address of a storage buffer.
    #[doc(alias = "loadBufInfo64")]
    fn buffer_address(&mut self, buffer: i8, index: Option<ValueId>) -> ValueId {
        let base = u32::from(self.prog.driver.io.buf_info_base);
        let offset = base.wrapping_add_signed(i32::from(buffer) * 16);
        let index = self.shift_index(index, 4);
        self.load_aux([U64; 2], offset, index)
    }

    /// The address of a uniform buffer, for those that are not bound in a compute shader.
    #[doc(alias = "loadUboInfo64")]
    fn uniform_address(&mut self, buffer: i8, index: Option<ValueId>) -> ValueId {
        let base = u32::from(self.prog.driver.io.ubo_info_base);
        let offset = (i32::from(buffer) * 16) as u32 / 2;
        let index = self.shift_index(index, 3);
        self.load_aux([U64; 2], base.wrapping_add(offset), index)
    }

    /// Replaces the operand in a buffer with one in global memory.
    fn use_address(&mut self, insn: InsnId, symbol: ValueId, address: ValueId) {
        if let Some(offset) = self.prog[insn].indirect(0, 0) {
            self.op2(Op::Add, U64, address, address, offset);
        }
        self.prog.set_indirect(insn, 0, 1, None);
        self.prog.set_indirect(insn, 0, 0, address);
        self.prog[symbol].reg.file = DataFile::MemoryGlobal;
    }

    #[doc(alias = "handleLDST")]
    pub(super) fn memory(&mut self, insn: InsnId) {
        let Some(symbol) = self.prog[insn].src(0) else {
            return;
        };
        let (offset, index) = {
            let insn = &self.prog[insn];
            (insn.indirect(0, 0), insn.indirect(0, 1))
        };
        let number = self.prog[symbol].reg.file_index;
        let stage = self.prog.stage;
        match self.prog[symbol].reg.file {
            DataFile::ShaderInput => {
                if let Some(offset) = offset.filter(|_| stage == Stage::Geometry) {
                    let bytes = self.ssa_op2(Op::Shl, U32, offset, 4);
                    self.prog.set_indirect(insn, 0, 0, bytes);
                }
                self.prog[insn].op = Op::Vfetch;
            }
            DataFile::ShaderOutput => self.prog[insn].op = Op::Vfetch,
            DataFile::MemoryConst => {
                let buffer = number.wrapping_sub(1);
                if stage == Stage::Compute && (buffer >= 6 || index.is_some()) {
                    let address = self.uniform_address(buffer, index);
                    self.use_address(insn, symbol, address);
                } else if let Some(index) = index {
                    let address = if let Some(offset) = offset {
                        self.ssa_op3(Op::Insbf, U32, index, 0x1010, offset)
                    } else {
                        self.ssa_op2(Op::Shl, U32, index, 16)
                    };
                    self.prog.set_indirect(insn, 0, 1, None);
                    self.prog.set_indirect(insn, 0, 0, address);
                    self.prog[insn].sub_op = sub_op::LDC_IS;
                }
            }
            DataFile::MemoryBuffer => {
                let address = self.buffer_address(number, index);
                self.use_address(insn, symbol, address);
            }
            _ => {}
        }
    }

    /// Shared memory needs nothing but the pair of operands for compare and swap.
    #[doc(alias = "handleATOM")]
    #[doc(alias = "handleCasExch")]
    pub(super) fn atomic(&mut self, insn: InsnId) {
        let Some(symbol) = self.prog[insn].src(0) else {
            return;
        };
        let in_buffer = self.prog[symbol].in_file(DataFile::MemoryBuffer);
        if in_buffer {
            let (offset, index) = (
                self.prog[insn].indirect(0, 0),
                self.prog[insn].indirect(0, 1),
            );
            let address = self.buffer_address(self.prog[symbol].reg.file_index, index);
            if let Some(offset) = offset {
                self.op2(Op::Add, U64, address, address, offset);
            }
            self.prog.set_indirect(insn, 0, 0, address);
            self.prog[symbol].reg.file = DataFile::MemoryGlobal;
        }
        let op = self.prog[insn].sub_op;
        if in_buffer && matches!(op, sub_op::ATOM_CAS | sub_op::ATOM_EXCH) {
            self.bld.set_position(self.prog, insn, true);
            let invalidate = self.op1(Op::Cctl, DataType::None, None, symbol);
            let address = self.prog[insn].indirect(0, 0);
            self.prog.set_indirect(invalidate, 0, 0, address);
            self.prog[invalidate].fixed = true;
            self.prog[invalidate].sub_op = sub_op::CCTL_IV;
        }
        if op == sub_op::ATOM_CAS {
            let (compare, swap) = (self.prog[insn].src(1), self.prog[insn].src(2));
            let pair = self.ssa_wide();
            self.bld.set_position(self.prog, insn, false);
            self.op2(Op::Merge, U64, pair, compare, swap);
            self.prog.set_src(insn, 1, pair);
            self.prog.set_src(insn, 2, pair);
        }
    }

    #[doc(alias = "handleBUFQ")]
    pub(super) fn buffer_size(&mut self, insn: InsnId) {
        self.prog[insn].op = Op::Mov;
        let index = self.prog[insn].indirect(0, 1);
        let buffer = self.prog[insn].src(0);
        let buffer = buffer.map_or(0, |symbol| self.prog[symbol].reg.file_index);
        let base = u32::from(self.prog.driver.io.buf_info_base);
        let offset = base.wrapping_add_signed(i32::from(buffer) * 16 + 8);
        let index = self.shift_index(index, 4);
        let size = self.load_aux([U32, U64], offset, index);
        self.prog.set_src(insn, 0, size);
        self.prog.set_indirect(insn, 0, 0, None);
        self.prog.set_indirect(insn, 0, 1, None);
    }
}
