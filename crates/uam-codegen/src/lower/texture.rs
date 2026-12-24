// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Textures and images.

use uam_nv50::{CondCode, DataType, ImgType, InsnId, Op, TexQuery, TexTarget, ValueId, sub_op};

use super::{Lowering, QUAD_ADD, QUAD_MOV2, SHFL_BOUND_QUAD, quad_op};
use crate::build::Build;

const F32: DataType = DataType::F32;
const U32: DataType = DataType::U32;

/// The handles of images follow those of the textures.
const IMAGES: u16 = 32;

impl Lowering<'_> {
    /// Loads the handle of a texture, with an index if there is one.
    #[doc(alias = "loadTexHandle")]
    fn texture_handle(&mut self, index: Option<ValueId>, slot: u16) -> ValueId {
        let base = u32::from(self.prog.driver.io.tex_bind_base);
        let index = index.map(|index| self.ssa_op2(Op::Shl, U32, index, 2));
        self.load_aux([U32; 2], base + u32::from(slot) * 4, index)
    }

    /// The place of the handle of a texture in the constant buffer of the driver.
    fn handle_place(&self, slot: u16) -> u16 {
        slot.wrapping_add(self.prog.driver.io.tex_bind_base / 4)
    }

    /// Divides the coordinates by the longest one.
    fn cube_coords(&mut self, coords: [Option<ValueId>; 3]) -> [ValueId; 3] {
        let [x, y, z] = coords.map(|coord| self.ssa_op1(Op::Abs, F32, coord));
        let factor = self.scratch();
        self.op2(Op::Max, F32, factor, x, y);
        self.op2(Op::Max, F32, factor, z, factor);
        self.op1(Op::Rcp, F32, factor, factor);
        coords.map(|coord| self.ssa_op2(Op::Mul, F32, coord, factor))
    }

    #[doc(alias = "handleTEX")]
    pub(super) fn texture(&mut self, insn: InsnId) {
        let op = self.prog[insn].op;
        let target = self.tex(insn).target;
        let dim = target.dim() + usize::from(target.is_cube());
        let arg = target.arg_count();
        let has_derivative = {
            let tex = self.prog[insn].tex();
            tex.is_some_and(|tex| tex.dpdx()[0].value().is_some())
        };
        if target.is_cube() && !has_derivative {
            let coords = [0, 1, 2].map(|c| self.prog[insn].src(c));
            let coords = self.cube_coords(coords);
            for (c, coord) in coords.into_iter().enumerate() {
                self.prog.set_src(insn, c, coord);
            }
        }
        self.set_handle(insn);
        if target.is_array() {
            let layer = self.scratch();
            let src = self.prog[insn].src(arg - if target.is_ms() { 2 } else { 1 });
            let ty = if op == Op::Txf { U32 } else { F32 };
            let cvt = self.cvt(DataType::U16, layer, ty, src);
            self.prog[cvt].saturate = op == Op::Txf;
            if op == Op::Txd {
                self.prog.set_src(insn, dim, layer);
            } else {
                for s in (1..=dim).rev() {
                    let src = self.prog[insn].src(s - 1);
                    self.prog.set_src(insn, s, src);
                }
                self.prog.set_src(insn, 0, layer);
            }
        }
        if let Some(handle) = self.prog[insn].indirect_r() {
            let place = if op == Op::Txd { 0 } else { arg };
            self.prog.set_indirect_r(insn, None);
            self.prog.move_sources(insn, place, 1);
            self.prog.set_src(insn, place, handle);
            let tex = self.tex(insn);
            tex.r_indirect_src = 0;
            tex.s_indirect_src = -1;
        }
        if self.tex(insn).use_offsets != 0 {
            self.set_offsets(insn, dim);
        }
    }

    /// Finds the handle of the texture and sampler.
    fn set_handle(&mut self, insn: InsnId) {
        let index = self.prog[insn].indirect_r();
        let op = self.prog[insn].op;
        let tex = self.tex(insn);
        let (r, s) = (tex.r, tex.s);
        if tex.r_indirect_src >= 0 || tex.s_indirect_src >= 0 {
            if !tex.bindless {
                let handle = self.texture_handle(index, r);
                let tex = self.tex(insn);
                tex.r = 0xff;
                tex.s = 0x1f;
                self.prog.set_indirect_r(insn, handle);
            }
            self.prog.set_indirect_s(insn, None);
        } else if r == s || op == Op::Txf {
            let place = if r == 0xffff {
                self.prog.driver.io.fbtex_bind_base / 4
            } else {
                self.handle_place(r)
            };
            let tex = self.tex(insn);
            tex.r = place;
            tex.s = 0;
        } else {
            let handle = self.scratch();
            let texture = self.texture_handle(None, r);
            let sampler = self.texture_handle(None, s);
            self.op3(Op::Insbf, U32, handle, texture, 0x1400, sampler);
            let tex = self.tex(insn);
            tex.r = 0;
            tex.s = 0;
            self.prog.set_indirect_r(insn, handle);
        }
    }

    /// The constant value of a component of an offset.
    fn constant_offset(&self, insn: InsnId, c: usize) -> Option<u32> {
        let value = self.prog[insn].tex()?.offset()[0][c].value()?;
        if self.prog[value].is_imm() {
            return Some(self.prog[value].reg.u32());
        }
        let mov = self.prog.unique_insn(value)?;
        let is_mov = self.prog[mov].op == Op::Mov;
        let imm = is_mov.then(|| self.prog.src_immediate(mov, 0)).flatten();
        imm.map(|imm| imm.u32())
    }

    /// Packs the offsets into operands.
    fn set_offsets(&mut self, insn: InsnId, dim: usize) {
        let op = self.prog[insn].op;
        let tex = self.tex(insn);
        let (target, count) = (tex.target, tex.use_offsets as usize);
        let has_handle = tex.r_indirect_src >= 0;
        let mut s = self.prog.src_count_in_file(insn, 0xff) as usize;
        if op != Op::Txd {
            if target.is_shadow() {
                s -= 1;
            }
            if self.prog[insn].src(s).is_some() {
                self.prog.move_sources(insn, s, 1);
            }
            if count == 4 && self.prog[insn].src(s + 1).is_some() {
                self.prog.move_sources(insn, s + 1, 1);
            }
        }
        if op == Op::Txg {
            for n in 0..count.div_ceil(2) {
                let packed = self.scratch();
                for m in (2 * n..count).take(2) {
                    for c in 0..2 {
                        let offset = self.prog[insn].tex();
                        let offset = offset.and_then(|tex| tex.offset()[m][c].value());
                        if m % 2 == 0 && c == 0 {
                            self.mov(packed, offset);
                        } else {
                            let field = 0x800 | ((m * 16 + c * 8) as u32 % 32);
                            self.op3(Op::Insbf, U32, packed, offset, field, packed);
                        }
                    }
                }
                self.prog.set_src(insn, s + n, packed);
            }
            return;
        }
        let packed = (0..3).fold(0, |packed, c| {
            let offset = self.constant_offset(insn, c).unwrap_or_default();
            packed | (offset & 0xf) << (c * 4)
        });
        if op != Op::Txd {
            let offset = self.load_imm(packed);
            self.prog.set_src(insn, s, offset);
            return;
        }
        let s = usize::from(has_handle) + dim;
        if target.is_array() {
            let layer = self.prog[insn].src(s);
            let both = self.scratch();
            let offset = self.load_imm(packed);
            self.op3(Op::Insbf, U32, both, offset, 0xc10, layer);
            self.prog.set_src(insn, s, both);
        } else {
            self.prog.move_sources(insn, s, 1);
            let offset = self.load_imm(packed << 16);
            self.prog.set_src(insn, s, offset);
        }
    }

    #[doc(alias = "handleTXD")]
    pub(super) fn texture_grad(&mut self, insn: InsnId) {
        let tex = self.tex(insn);
        let target = tex.target;
        let dim = target.dim() + usize::from(target.is_cube());
        let mut arg = target.arg_count();
        let has_handle = tex.r_indirect_src >= 0 || tex.s_indirect_src >= 0;
        let has_offset = !target.is_array() && tex.use_offsets != 0;
        let expected = arg + usize::from(has_handle) + usize::from(has_offset);
        if expected > 4 || dim > 2 || target.is_shadow() {
            self.prog[insn].op = Op::Tex;
        }
        self.texture(insn);
        while self.prog[insn].src(arg).is_some() {
            arg += 1;
        }
        self.tex(insn).deriv_all = true;
        if self.prog[insn].op == Op::Tex {
            self.quad_texture(insn);
            return;
        }
        for c in 0..dim {
            let Some(tex) = self.prog[insn].tex() else {
                return;
            };
            let (dx, dy) = (tex.dpdx()[c], tex.dpdy()[c]);
            self.prog.set_src_ref(insn, arg + c * 2, dx);
            self.prog.set_src_ref(insn, arg + c * 2 + 1, dy);
            self.prog.set_dpdx(insn, c, None);
            self.prog.set_dpdy(insn, c, None);
        }
        // The second group of operands has to be complete.
        let end = arg + 2 * dim;
        if (4..7).contains(&end) {
            if self.prog[insn].src(end).is_some() {
                self.prog.move_sources(insn, end, 7 - end as isize);
            }
            for s in end..7 {
                let zero = self.load_imm(0);
                self.prog.set_src(insn, s, zero);
            }
        }
    }

    /// Reads a texture with given derivatives once for each pixel of the quad. The other pixels get
    /// coordinates that differ by the derivatives.
    #[doc(alias = "handleManualTXD")]
    fn quad_texture(&mut self, insn: InsnId) {
        const ACROSS: u16 = quad_op([QUAD_MOV2, QUAD_ADD, QUAD_MOV2, QUAD_ADD]);
        const DOWN: u16 = quad_op([QUAD_MOV2, QUAD_MOV2, QUAD_ADD, QUAD_ADD]);
        self.prog[insn].op = Op::Tex;
        let tex = self.tex(insn);
        let target = tex.target;
        let has_handle = tex.r_indirect_src >= 0;
        let dim = target.dim() + usize::from(target.is_cube());
        let array = usize::from(target.is_array());
        let reference = array + dim + usize::from(has_handle);
        let srcs: Vec<_> = (0..=reference).map(|s| self.prog[insn].src(s)).collect();
        let derivatives = self.prog[insn].tex().map(|tex| [*tex.dpdx(), *tex.dpdy()]);
        let derivatives = derivatives.unwrap_or_default();
        let dsts = self.prog[insn].defs().iter().map_while(|&dst| dst);
        let dsts: Vec<_> = dsts.collect();

        let coords: Vec<_> = (0..dim).map(|_| self.scratch()).collect();
        let [layer, shadow, delta] = [self.scratch(), self.scratch(), self.scratch()];
        let mut results = vec![[None; 4]; dsts.len()];
        for lane in 0..4 {
            self.op0(Op::Quadon);
            if lane != 0 {
                if target.is_array() {
                    self.op3(Op::Shfl, F32, layer, srcs[0], lane, SHFL_BOUND_QUAD);
                }
                if target.is_shadow() {
                    self.op3(
                        Op::Shfl,
                        F32,
                        shadow,
                        srcs[reference],
                        lane,
                        SHFL_BOUND_QUAD,
                    );
                }
            }
            for (&coord, &src) in coords.iter().zip(&srcs[array..]) {
                self.op3(Op::Shfl, F32, coord, src, lane, SHFL_BOUND_QUAD);
            }
            for (derivative, op) in derivatives.iter().zip([ACROSS, DOWN]) {
                for (&coord, src) in coords.iter().zip(derivative) {
                    self.op3(Op::Shfl, F32, delta, src.value(), lane, SHFL_BOUND_QUAD);
                    let add = self.op2(Op::Quadop, F32, coord, delta, coord);
                    self.prog[add].sub_op = op;
                    self.prog[add].lanes = 1;
                }
            }
            let coords = match coords[..] {
                [x, y, z] if target.is_cube() => self.cube_coords([x, y, z].map(Some)).to_vec(),
                _ => coords.clone(),
            };
            let tex = self.prog.clone_insn_forward(insn);
            self.bld.insert(self.prog, tex);
            if lane != 0 {
                if target.is_array() {
                    self.prog.set_src(tex, 0, layer);
                }
                if target.is_shadow() {
                    self.prog.set_src(tex, reference, shadow);
                }
            }
            for (c, coord) in coords.into_iter().enumerate() {
                self.prog.set_src(tex, c + array, coord);
            }
            let values: Vec<_> = (0..dsts.len()).map(|d| self.prog[tex].def(d)).collect();
            if lane != 0 {
                for &value in &values {
                    self.op3(Op::Shfl, F32, value, value, 0, SHFL_BOUND_QUAD);
                }
            }
            self.op0(Op::Quadpop);
            for (result, value) in results.iter_mut().zip(values) {
                let own = self.ssa();
                let mov = self.mov(own, value);
                self.prog[mov].fixed = true;
                self.prog[mov].lanes = 1 << lane;
                result[lane as usize] = Some(own);
            }
        }
        for (dst, lanes) in dsts.into_iter().zip(results) {
            let union = self.bld.mk_op(self.prog, Op::Union, U32, dst);
            for (lane, value) in lanes.into_iter().enumerate() {
                self.prog.set_src(union, lane, value);
            }
        }
        self.prog.remove(insn);
    }

    #[doc(alias = "handleTXQ")]
    pub(super) fn texture_query(&mut self, insn: InsnId) {
        let slot = self.tex(insn).r;
        if self.tex(insn).r_indirect_src < 0 {
            self.tex(insn).r = self.handle_place(slot);
            return;
        }
        let handle = self.prog[insn].indirect_r();
        self.prog.set_indirect_s(insn, None);
        let tex = self.tex(insn);
        tex.s_indirect_src = -1;
        tex.r = 0xff;
        tex.s = 0x1f;
        self.prog.set_indirect_r(insn, None);
        self.prog.move_sources(insn, 0, 1);
        self.prog.set_src(insn, 0, handle);
        self.tex(insn).r_indirect_src = 0;
    }

    /// The hardware returns fixed point numbers in the other order.
    #[doc(alias = "handleTXLQ")]
    pub(super) fn texture_lod(&mut self, insn: InsnId) {
        let tex = self.tex(insn);
        tex.mask = match tex.mask {
            1 => 2,
            2 => 1,
            mask => mask,
        };
        let mask = tex.mask;
        self.texture(insn);
        self.bld.set_position(self.prog, insn, true);
        for d in 0..2 {
            let Some(dst) = self.prog[insn].def(d) else {
                continue;
            };
            let signed = mask != 2 && d == 0;
            let ty = if signed { DataType::S16 } else { DataType::U16 };
            self.cvt(F32, dst, ty, dst);
            let factor = self.load_imm_f32(1.0 / 256.0);
            self.op2(Op::Mul, F32, dst, dst, factor);
        }
        if mask == 3 {
            let (a, b) = (self.prog[insn].def(0), self.prog[insn].def(1));
            let copy = self.scratch();
            self.mov(copy, a);
            self.mov(a, b);
            self.mov(b, copy);
        }
    }

    /// The logarithm of the number of samples in a direction.
    #[doc(alias = "loadMsAdjInfo32")]
    fn sample_shift(
        &mut self,
        target: TexTarget,
        c: usize,
        slot: u16,
        mut index: Option<ValueId>,
        mut bindless: bool,
    ) -> ValueId {
        if index.is_some() && !bindless {
            bindless = true;
            index = Some(self.texture_handle(index, slot.wrapping_add(IMAGES)));
        }
        let samples = self.ssa();
        let query = self.prog.new_tex(Op::Txq);
        let place = self.handle_place(slot.wrapping_add(IMAGES));
        let tex = self.tex(query);
        tex.target = target;
        tex.query = TexQuery::Type;
        tex.mask = 0x4;
        tex.r = if bindless { 0xff } else { place };
        tex.s = 0x1f;
        tex.r_indirect_src = if bindless { 0 } else { -1 };
        self.prog.set_def(query, 0, samples);
        let handle = if bindless {
            index
        } else {
            Some(self.load_imm(0))
        };
        self.prog.set_src(query, 0, handle);
        let level = self.load_imm(0);
        self.prog.set_src(query, 1, level);
        self.bld.insert(self.prog, query);
        if c == 0 {
            let sum = self.ssa_op2(Op::Add, U32, samples, 2);
            self.ssa_op2(Op::Shr, U32, sum, 2)
        } else {
            let more = self.ssa();
            self.set(CondCode::GT, [U32; 2], more, samples, 2);
            self.ssa_op2(Op::And, U32, more, 1)
        }
    }

    #[doc(alias = "handleSUQ")]
    pub(super) fn image_size(&mut self, insn: InsnId) {
        let mut index = self.prog[insn].indirect_r();
        let tex = self.tex(insn);
        let (target, slot, mask) = (tex.target, tex.r, tex.mask);
        let mut bindless = tex.bindless;
        if !bindless && index.is_some() {
            bindless = true;
            index = Some(self.texture_handle(index, slot.wrapping_add(IMAGES)));
        }
        let place = self.handle_place(slot.wrapping_add(IMAGES));
        let tex = self.tex(insn);
        tex.r = if bindless { 0xff } else { place };
        tex.s = 0x1f;
        self.prog.set_indirect_r(insn, None);
        let handle = if bindless {
            index
        } else {
            Some(self.load_imm(0))
        };
        self.prog.set_src(insn, 0, handle);
        self.tex(insn).r_indirect_src = if bindless { 0 } else { -1 };
        let level = self.load_imm(0);
        self.prog.set_src(insn, 1, level);
        self.tex(insn).query = TexQuery::Dims;
        self.prog[insn].op = Op::Txq;
        // The results are only there for the bits of the mask.
        let result = |c: u32| (mask & ((1 << c) - 1)).count_ones() as usize;
        if mask & 4 != 0 && target.is_cube() {
            let layers = self.prog[insn].def(result(2));
            self.bld.set_position(self.prog, insn, true);
            let faces = self.load_imm(6);
            self.op2(Op::Div, U32, layers, layers, faces);
        }
        if mask & 8 != 0 {
            let mut samples = insn;
            if mask != 8 {
                let d = result(3);
                let dst = self.prog[insn].def(d);
                self.prog.set_def(insn, d, None);
                self.tex(insn).mask &= 7;
                samples = self.prog.clone_insn(insn);
                self.prog.set_def(samples, 0, dst);
                self.prog.insert_after(insn, samples);
            }
            let tex = self.tex(samples);
            tex.mask = 4;
            tex.query = TexQuery::Type;
        }
        if target.is_ms() {
            self.bld.set_position(self.prog, insn, true);
            for c in [0, 1] {
                if mask & 1 << c != 0 {
                    let size = self.prog[insn].def(result(c));
                    let shift = self.sample_shift(target, c as usize, slot, index, bindless);
                    self.op2(Op::Shr, U32, size, size, shift);
                }
            }
        }
    }

    /// Images do not have samples, so they get a multiple of the size.
    #[doc(alias = "adjustCoordinatesMS")]
    fn sample_coords(&mut self, insn: InsnId) {
        let tex = self.tex(insn);
        if !tex.target.is_ms() {
            return;
        }
        let arg = tex.target.arg_count();
        let target = tex.target.without_ms();
        tex.target = target;
        let (slot, bindless) = (tex.r, tex.bindless);
        let coords = [0, 1].map(|c| self.prog[insn].src(c));
        let sample = self.prog[insn].src(arg - 1);
        let scaled = [self.ssa(), self.ssa()];
        let number = self.ssa();
        let index = self.prog[insn].indirect_r();
        let shifts = [0, 1].map(|c| self.sample_shift(target, c, slot, index, bindless));
        for ((dst, coord), shift) in scaled.into_iter().zip(coords).zip(shifts) {
            self.op2(Op::Shl, U32, dst, coord, shift);
        }
        // Two bits for each coordinate of the eight samples.
        let table = self.ssa_op1(Op::Mov, U32, 0x5050_ee44);
        self.op2(Op::And, U32, number, sample, 7);
        let fields = [2 << 8, (2 << 8) + 16];
        let deltas = fields.map(|field| self.ssa_op3(Op::Shladd, U32, number, 1, field));
        for delta in deltas {
            self.op2(Op::Extbf, U32, delta, table, delta);
        }
        for (coord, delta) in scaled.into_iter().zip(deltas) {
            self.op2(Op::Add, U32, coord, coord, delta);
        }
        for (s, coord) in scaled.into_iter().enumerate() {
            self.prog.set_src(insn, s, coord);
        }
        self.prog.move_sources(insn, arg, -1);
    }

    #[doc(alias = "handleSurfaceOpGM107")]
    #[doc(alias = "processSurfaceCoordsGM107")]
    pub(super) fn surface(&mut self, insn: InsnId) {
        let tex = self.tex(insn);
        let (target, slot, bindless) = (tex.target, tex.r, tex.bindless);
        let layered = target.is_array() || target.is_cube();
        let coords = target.dim() + usize::from(layered);
        let index = self.prog[insn].indirect_r();
        self.sample_coords(insn);
        let op = self.prog[insn].op;
        let values = match op {
            Op::Sustp => 4,
            Op::Suredp if self.prog[insn].sub_op == sub_op::ATOM_CAS => 2,
            Op::Suredp => 1,
            _ => 0,
        };
        let handle = if bindless {
            index
        } else if index.is_some() {
            Some(self.texture_handle(index, slot.wrapping_add(IMAGES)))
        } else {
            let place = self.handle_place(slot.wrapping_add(IMAGES));
            Some(self.imm(place.into()))
        };
        self.prog.set_src(insn, coords + values, handle);
        match op {
            Op::Suldp => self.convert_format(insn),
            Op::Suredp => self.prog[insn].op = Op::Suredb,
            _ => {}
        }
    }

    /// Images are loaded as bytes, so the components have to be converted.
    #[doc(alias = "convertSurfaceFormat")]
    fn convert_format(&mut self, insn: InsnId) {
        let format = self.tex(insn).format.unwrap_or_default();
        let (bits, ty) = (format.bits().map(u32::from), format.ty());
        let width: u32 = bits.iter().sum();
        self.prog[insn].op = Op::Suldb;
        self.prog[insn].set_type(DataType::of_size(width / 8), DataType::U8);
        let mut words = [None; 4];
        for word in &mut words[..width.div_ceil(32).max(1) as usize] {
            *word = Some(self.ssa());
        }
        let dsts = [0, 1, 2, 3].map(|d| self.prog[insn].def(d));
        for (d, word) in words.into_iter().enumerate() {
            self.prog.set_def(insn, d, word);
        }
        self.bld.set_position(self.prog, insn, true);

        let is_float = matches!(ty, ImgType::Float | ImgType::Unorm | ImgType::Snorm);
        let d_type = match ty {
            ImgType::Uint => U32,
            ImgType::Sint => DataType::S32,
            _ => F32,
        };
        let mut start = 0;
        for (c, dst) in dsts.into_iter().enumerate() {
            let size = bits[c];
            let at = start;
            start += size;
            let Some(dst) = dst else {
                continue;
            };
            if c >= format.components() {
                let one = u32::from(c == 3);
                if is_float {
                    self.bld.load_imm_f32(self.prog, dst, one as f32);
                } else {
                    self.bld.load_imm(self.prog, dst, one);
                }
                continue;
            }
            let signed = matches!(ty, ImgType::Sint | ImgType::Snorm);
            let s_type = match (ty, size) {
                (ImgType::Float, 16) => DataType::F16,
                (ImgType::Float, _) => F32,
                (ImgType::Unorm | ImgType::Snorm, 8) => {
                    DataType::of_size_and_kind(1, false, signed)
                }
                (ImgType::Unorm | ImgType::Snorm, _) => {
                    DataType::of_size_and_kind(2, false, signed)
                }
                _ => DataType::of_size_and_kind((size / 8).clamp(1, 4), false, signed),
            };
            match size {
                32 => {
                    self.mov(dst, words[c]);
                }
                16 => {
                    let cvt = self.cvt(d_type, dst, s_type, words[c / 2]);
                    let shift = u32::from(ty != ImgType::Float);
                    self.prog[cvt].sub_op = (c as u16 & 1) << shift;
                }
                8 => {
                    let cvt = self.cvt(d_type, dst, s_type, words[0]);
                    self.prog[cvt].sub_op = c as u16;
                }
                _ => {
                    let word = words[at as usize / 32];
                    self.op2(Op::Extbf, U32, dst, word, (at % 32) | (size << 8));
                    if matches!(ty, ImgType::Unorm | ImgType::Snorm) {
                        self.cvt(F32, dst, s_type, dst);
                    }
                }
            }
            match ty {
                ImgType::Unorm | ImgType::Snorm => {
                    let max = (1u32 << (size - u32::from(signed))) - 1;
                    let factor = self.load_imm_f32(1.0 / max as f32);
                    self.op2(Op::Mul, F32, dst, dst, factor);
                }
                ImgType::Float if size < 16 => {
                    let shift = self.load_imm(15 - size);
                    self.op2(Op::Shl, U32, dst, dst, shift);
                    self.cvt(F32, dst, DataType::F16, dst);
                }
                _ => {}
            }
        }
    }
}
