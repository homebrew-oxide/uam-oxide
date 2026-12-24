// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Values that the hardware or the driver gives to a shader.

use uam_nv50::{DataFile, DataType, InsnId, Op, RoundMode, SysVal, ValueId, interp, sub_op};
use uam_tgsi::Primitive;
use uam_types::Stage;

use super::Lowering;
use crate::build::Build;

const F32: DataType = DataType::F32;
const S32: DataType = DataType::S32;
const U32: DataType = DataType::U32;

impl Lowering<'_> {
    fn interpolate(&mut self, mode: u8, dst: Option<ValueId>, address: u32) -> InsnId {
        let bld = &mut self.bld;
        bld.mk_interp(self.prog, mode, dst, address as i32, None)
    }

    fn pixel_info(&mut self, sub_op: u16, dst: Option<ValueId>) {
        let insn = self.op1(Op::Pixld, U32, dst, 0);
        self.prog[insn].sub_op = sub_op;
    }

    #[doc(alias = "handleRDSV")]
    pub(super) fn read_sysval(&mut self, insn: InsnId) {
        let Some(symbol) = self.prog[insn].src(0) else {
            return;
        };
        let (sv, index) = self.prog[symbol].reg.sv();
        let dst = self.prog[insn].def(0);
        let Some(address) = self.prog.sv_address(DataFile::ShaderInput, symbol) else {
            self.read_special_register(insn, sv, index);
            return;
        };
        let io = &self.prog.driver.io;
        let (aux, sample_info) = (io.aux_cb_slot as i8, io.sample_info_base);
        match sv {
            SysVal::Position => {
                let offset = self.prog[insn].src(1);
                if offset.is_some() {
                    let interp = self.interpolate(interp::LINEAR | interp::OFFSET, dst, address);
                    self.prog.set_src(interp, 1, offset);
                } else {
                    self.interpolate(interp::LINEAR, dst, address);
                }
            }
            SysVal::Face => {
                self.interpolate(interp::FLAT, dst, address);
                if self.prog[insn].d_type == F32 {
                    self.op2(Op::Or, U32, dst, dst, 1);
                    self.op1(Op::Neg, S32, dst, dst);
                    self.cvt(F32, dst, S32, dst);
                }
            }
            SysVal::TessCoord => self.tess_coord(dst, index),
            SysVal::NTid | SysVal::NCtaId | SysVal::GridId if index == 3 => {
                let one = self.imm((sv != SysVal::GridId).into());
                self.prog[insn].op = Op::Mov;
                self.prog.set_src(insn, 0, one);
                return;
            }
            SysVal::NTid | SysVal::NCtaId | SysVal::GridId | SysVal::WorkDim => {
                let address = address.wrapping_add(self.prog.driver.compute.grid_info_base);
                self.load_driver_value(U32, dst, aux, address, None);
            }
            SysVal::SampleIndex => self.pixel_info(sub_op::PIXLD_SAMPLEID, dst),
            SysVal::SamplePos => {
                let sample = self.scratch();
                self.pixel_info(sub_op::PIXLD_SAMPLEID, Some(sample));
                let offset = self.sample_offset(Some(sample));
                self.load_driver_value(F32, dst, aux, sample_info.into(), Some(offset));
                self.op2(Op::Extbf, U32, dst, dst, 0x040c + index as u32 * 16);
                self.cvt(F32, dst, U32, dst);
                self.op2(Op::Mul, F32, dst, dst, 1.0f32 / 16.0);
            }
            SysVal::SampleMask => {
                self.pixel_info(sub_op::PIXLD_COVMASK, dst);
                let sample = self.ssa();
                self.pixel_info(sub_op::PIXLD_SAMPLEID, Some(sample));
                let [masked, bit] = [self.ssa(), self.ssa()];
                let one = self.load_imm(1);
                self.op2(Op::Shl, U32, bit, one, sample);
                self.op2(Op::And, U32, masked, dst, bit);
                if self.prog.driver.fragment.persample_invocation {
                    self.mov(dst, masked);
                } else {
                    let select = self.op3(Op::Selp, U32, dst, dst, masked, 0);
                    self.prog[select].sub_op = 1;
                }
            }
            SysVal::BaseVertex | SysVal::BaseInstance | SysVal::DrawId => {
                let base = u32::from(self.prog.driver.io.draw_info_base);
                let offset = 4 * (sv as u32 - SysVal::BaseVertex as u32);
                self.load_driver_value(U32, dst, aux, base + offset, None);
            }
            _ if self.prog.stage == Stage::Fragment => {
                self.interpolate(interp::FLAT, dst, address);
            }
            _ => {
                let per_patch = self.prog[insn].per_patch;
                let mut vertex = None;
                if self.prog.stage == Stage::TessEval && !per_patch {
                    vertex = Some(self.ssa_op1(Op::Pfetch, U32, 0));
                }
                let attribute = self.prog[insn].indirect(0, 0);
                let ty = self.prog[insn].d_type;
                let file = DataFile::ShaderInput;
                let fetch = self.fetch(file, dst, ty, address, [attribute, vertex]);
                self.prog[fetch].per_patch = per_patch;
            }
        }
        self.prog.remove(insn);
    }

    /// Values that have their own register instead of an address.
    fn read_special_register(&mut self, insn: InsnId, sv: SysVal, index: i32) {
        if index == 3 {
            let zero = self.imm(0);
            self.prog[insn].op = Op::Mov;
            self.prog.set_src(insn, 0, zero);
        } else if sv == SysVal::Tid {
            let ids = self.scratch();
            let symbol = self.sysval(SysVal::CombinedTid, 0);
            self.op1(Op::Rdsv, U32, ids, symbol);
            self.prog[insn].op = Op::Extbf;
            self.prog.set_src(insn, 0, ids);
            let field = [0x1000, 0x0a10, 0x061a].get(index as usize);
            if let Some(&field) = field {
                let field = self.imm(field);
                self.prog.set_src(insn, 1, field);
            }
        }
        if sv == SysVal::VertexCount {
            let dst = self.prog[insn].def(0);
            self.bld.set_position(self.prog, insn, true);
            self.op2(Op::Extbf, U32, dst, dst, 0x808);
        }
    }

    fn load_driver_value(
        &mut self,
        ty: DataType,
        dst: Option<ValueId>,
        buffer: i8,
        offset: u32,
        address: Option<ValueId>,
    ) {
        let file = DataFile::MemoryConst;
        let symbol = self.bld.mk_symbol(self.prog, file, buffer, U32, offset);
        self.bld.mk_load(self.prog, ty, dst, symbol, address);
    }

    fn fetch(
        &mut self,
        file: DataFile,
        dst: Option<ValueId>,
        ty: DataType,
        address: u32,
        [attribute, vertex]: [Option<ValueId>; 2],
    ) -> InsnId {
        let bld = &mut self.bld;
        bld.mk_fetch(self.prog, dst, ty, file, address as i32, attribute, vertex)
    }

    #[doc(alias = "readTessCoord")]
    fn tess_coord(&mut self, dst: Option<ValueId>, c: i32) {
        let lane = self.ssa();
        let symbol = self.sysval(SysVal::LaneId, 0);
        self.op1(Op::Rdsv, U32, lane, symbol);
        let (x, y) = match c {
            0 => (dst, None),
            1 => (None, dst),
            _ if self.prog.driver.tess.domain != Some(Primitive::Triangles) => {
                let zero = self.load_imm(0);
                self.mov(dst, zero);
                return;
            }
            _ => (Some(self.ssa()), Some(self.ssa())),
        };
        let file = DataFile::ShaderOutput;
        if x.is_some() {
            self.fetch(file, x, F32, 0x2f0, [None, Some(lane)]);
        }
        if y.is_some() {
            self.fetch(file, y, F32, 0x2f4, [None, Some(lane)]);
        }
        if c == 2 {
            self.op2(Op::Add, F32, dst, x, y);
            let one = self.load_imm_f32(1.0);
            self.op2(Op::Sub, F32, dst, one, dst);
        }
    }

    /// The place of a sample in the table of the driver, which depends on the pixel.
    #[doc(alias = "calculateSampleOffset")]
    fn sample_offset(&mut self, sample: Option<ValueId>) -> ValueId {
        let offset = self.scratch();
        self.op3(Op::Insbf, U32, offset, sample, 0x0302, 0);
        let symbols = [0, 1].map(|c| self.sysval(SysVal::Position, c));
        let coord = self.scratch();
        for (symbol, field) in symbols.into_iter().zip([0x0105, 0x0206]) {
            let address = self.prog.sv_address(DataFile::ShaderInput, symbol);
            self.interpolate(interp::LINEAR, Some(coord), address.unwrap_or_default());
            let cvt = self.cvt(U32, coord, F32, coord);
            self.prog[cvt].rnd = RoundMode::Zi;
            self.op3(Op::Insbf, U32, offset, coord, field, offset);
        }
        offset
    }

    #[doc(alias = "handlePIXLD")]
    pub(super) fn pixel_load(&mut self, insn: InsnId) {
        if self.prog[insn].sub_op != sub_op::PIXLD_OFFSET {
            return;
        }
        let io = &self.prog.driver.io;
        let (aux, base) = (io.aux_cb_slot as i8, u32::from(io.sample_info_base));
        let (dst, sample) = (self.prog[insn].def(0), self.prog[insn].src(0));
        let file = DataFile::MemoryConst;
        let symbol = self.bld.mk_symbol(self.prog, file, aux, U32, base);
        let offset = self.sample_offset(sample);
        self.bld.mk_load(self.prog, F32, dst, symbol, offset);
        self.prog.remove(insn);
    }
}
