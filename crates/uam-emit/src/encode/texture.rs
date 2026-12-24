// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{DataFile, DataType, Op, Tex, TexQuery, TexTarget, sub_op};

use super::Encoder;

/// The mask of a short texture instruction. Some have the same number, as the count of the
/// results tells them apart.
#[doc(alias = "getTEXSMask")]
fn scalar_mask(mask: u8) -> u32 {
    match mask {
        0x2 | 0xb => 1,
        0x4 | 0xd => 2,
        0x8 | 0xe => 3,
        0x3 | 0xf => 4,
        0x9 => 5,
        0xa => 6,
        0xc => 7,
        _ => 0,
    }
}

#[doc(alias = "getTEXSTarget")]
fn scalar_target(op: Op, tex: &Tex) -> u32 {
    let is_level = op == Op::Txl;
    match tex.target {
        TexTarget::D2 | TexTarget::Rect if tex.level_zero => 0x2,
        TexTarget::D2 | TexTarget::Rect if is_level => 0x3,
        TexTarget::D2 | TexTarget::Rect => 0x1,
        TexTarget::D2Shadow | TexTarget::RectShadow if tex.level_zero => 0x6,
        TexTarget::D2Shadow | TexTarget::RectShadow if is_level => 0x5,
        TexTarget::D2Shadow | TexTarget::RectShadow => 0x4,
        TexTarget::D2Array => 0x7 + u32::from(tex.level_zero),
        TexTarget::D2ArrayShadow => 0x9,
        TexTarget::D3 => 0xa + u32::from(tex.level_zero),
        TexTarget::Cube => 0xc + u32::from(is_level),
        _ => 0x0,
    }
}

#[doc(alias = "getTLDSTarget")]
fn scalar_fetch_target(tex: &Tex) -> u32 {
    let has_offset = tex.use_offsets != 0;
    match tex.target {
        TexTarget::D1 => u32::from(!tex.level_zero),
        TexTarget::D2 | TexTarget::Rect => match (tex.level_zero, has_offset) {
            (true, false) => 0x2,
            (true, true) => 0x4,
            (false, false) => 0x5,
            (false, true) => 0xc,
        },
        TexTarget::D2Ms => 0x6,
        TexTarget::D3 => 0x7,
        TexTarget::D2Array => 0x8,
        _ => 0x0,
    }
}

/// Textures and images.
impl<'a> Encoder<'a> {
    /// Encodes an instruction for textures with the parts that all of them have.
    fn texture(&mut self, bound: u32, indirect: u32) -> Option<&'a Tex> {
        let tex = &self.insn.tex()?.tex;
        if tex.r_indirect_src >= 0 {
            self.op(indirect);
        } else {
            self.op(bound);
            self.field(0x24, 13, tex.r.into());
        }
        self.flag(0x31, tex.live_only);
        self.field(0x1f, 4, tex.mask.into());
        self.src0_and_def();
        Some(tex)
    }

    /// The kind of the texture and the second operand.
    fn target(&mut self, tex: &Tex) {
        let dim = if tex.target.is_cube() {
            3
        } else {
            tex.target.dim() as u32 - 1
        };
        self.field(0x1d, 2, dim);
        self.flag(0x1c, tex.target.is_array());
        self.src_gpr(0x14, if self.insn.pred_src == 1 { 2 } else { 1 });
    }

    pub fn tex(&mut self) {
        let Some(tex) = self.texture(0xc038_0000, 0xdeb8_0000) else {
            return;
        };
        self.target(tex);
        let level = match self.insn.op {
            _ if tex.level_zero => 1,
            Op::Txb => 2,
            Op::Txl => 3,
            _ => 0,
        };
        let is_indirect = tex.r_indirect_src >= 0;
        self.field(if is_indirect { 0x25 } else { 0x37 }, 2, level);
        self.flag(if is_indirect { 0x24 } else { 0x36 }, tex.use_offsets == 1);
        self.flag(0x32, tex.target.is_shadow());
        self.flag(0x23, tex.deriv_all);
    }

    pub fn texs(&mut self) {
        let Some(tex) = self.insn.tex().map(|tex| &tex.tex) else {
            return;
        };
        match self.insn.op {
            Op::Txg => {
                self.op(0xdf00_0000);
                self.field(0x34, 2, tex.gather_comp.into());
                self.flag(0x33, tex.use_offsets == 1);
                self.flag(0x32, tex.target.is_shadow());
            }
            Op::Txf => {
                self.op(0xda00_0000);
                self.field(0x35, 4, scalar_fetch_target(tex));
                self.field(0x32, 3, scalar_mask(tex.mask));
            }
            op => {
                self.op(0xd800_0000);
                self.field(0x35, 4, scalar_target(op, tex));
                self.field(0x32, 3, scalar_mask(tex.mask));
            }
        }
        self.flag(0x31, tex.live_only);
        self.field(0x24, 13, tex.r.into());
        self.def_gpr(0x1c, 1);
        self.gpr(0x14, self.src(1));
        self.src0_and_def();
    }

    pub fn tld(&mut self) {
        if let Some(tex) = self.texture(0xdc38_0000, 0xdd38_0000) {
            self.target(tex);
            self.flag(0x37, !tex.level_zero);
            self.flag(0x32, tex.target.is_ms());
            self.flag(0x23, tex.use_offsets == 1);
        }
    }

    pub fn tld4(&mut self) {
        if let Some(tex) = self.texture(0xc838_0000, 0xdef8_0000) {
            self.target(tex);
            let at = if tex.r_indirect_src >= 0 { 0x24 } else { 0x36 };
            self.field(at + 2, 2, tex.gather_comp.into());
            self.flag(at + 1, tex.use_offsets == 4);
            self.flag(at, tex.use_offsets == 1);
            self.flag(0x32, tex.target.is_shadow());
            self.flag(0x23, tex.deriv_all);
        }
    }

    pub fn txd(&mut self) {
        if let Some(tex) = self.texture(0xde38_0000, 0xde78_0000) {
            self.target(tex);
            self.flag(0x23, tex.use_offsets == 1);
        }
    }

    pub fn tmml(&mut self) {
        if let Some(tex) = self.texture(0xdf58_0000, 0xdf60_0000) {
            self.target(tex);
            self.flag(0x23, tex.deriv_all);
        }
    }

    pub fn txq(&mut self) {
        if let Some(tex) = self.texture(0xdf48_0000, 0xdf50_0000) {
            let query = match tex.query {
                TexQuery::Dims => 0x01,
                TexQuery::Type => 0x02,
                TexQuery::SamplePosition => 0x05,
                TexQuery::Filter => 0x10,
                TexQuery::Lod => 0x12,
                TexQuery::Wrap => 0x14,
                TexQuery::BorderColour => 0x16,
            };
            self.field(0x16, 6, query);
        }
    }

    pub fn depbar(&mut self) {
        self.op(0xf0f0_0000);
        self.flag(0x1d, true);
        self.field(0x1a, 3, 5);
        self.field(0x14, 6, self.insn.sub_op.into());
        self.field(0x00, 6, self.insn.sub_op.into());
    }

    /// The kind of the image and whether the instruction works on bytes.
    #[doc(alias = "emitSUTarget")]
    fn surface(&mut self) {
        let is_raw = matches!(self.insn.op, Op::Sustb | Op::Suldb | Op::Suredb);
        self.flag(0x34, is_raw);
        let target = match self.insn.tex().map(|tex| tex.tex.target) {
            Some(TexTarget::Buffer) => 2,
            Some(TexTarget::D1Array) => 4,
            Some(TexTarget::D2 | TexTarget::Rect) => 6,
            Some(TexTarget::D2Array | TexTarget::Cube | TexTarget::CubeArray) => 8,
            Some(TexTarget::D3) => 10,
            _ => 0,
        };
        self.field(0x20, 4, target);
    }

    #[doc(alias = "emitSUHandle")]
    fn surface_handle(&mut self, s: usize) {
        if self.file(s) == DataFile::Gpr {
            self.src_gpr(0x27, s);
        } else {
            self.flag(0x33, true);
            self.field(0x24, 13, self.immediate(s));
        }
    }

    pub fn sust(&mut self) {
        self.op(0xeb20_0000);
        self.surface();
        self.cache_mode(0x18);
        self.field(0x14, 4, 0xf);
        self.src_gpr(0x08, 0);
        self.src_gpr(0x00, 1);
        self.surface_handle(2);
    }

    pub fn suld(&mut self) {
        let ty = match self.insn.d_type {
            DataType::S8 => 1,
            DataType::U16 => 2,
            DataType::S16 => 3,
            DataType::U32 => 4,
            DataType::U64 => 5,
            DataType::B128 => 6,
            _ => 0,
        };
        self.op(0xeb00_0000);
        self.surface();
        self.cache_mode(0x18);
        self.field(0x14, 3, ty);
        self.src0_and_def();
        self.surface_handle(1);
    }

    pub fn sured(&mut self) {
        let is_cas = self.insn.sub_op == sub_op::ATOM_CAS;
        self.op(if is_cas { 0xeac0_0000 } else { 0xea60_0000 });
        self.surface();
        let ty = match self.insn.d_type {
            DataType::B128 => 0,
            _ => self.atomic_type(),
        };
        self.field(0x24, 3, ty);
        let operation = if is_cas { 0 } else { self.atomic_operation() };
        self.field(0x1d, 4, operation);
        self.src_gpr(0x14, 1);
        self.src0_and_def();
        self.surface_handle(2);
    }
}
