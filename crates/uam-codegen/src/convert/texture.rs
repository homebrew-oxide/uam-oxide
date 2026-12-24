// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Textures, images, buffers and interpolation.

use uam_nv50::{
    CacheMode, DataType, InsnId, Op, RoundMode, SysVal, TexQuery, TexTarget, ValueId, interp,
    sub_op,
};
use uam_tgsi::{File, Indirect, Opcode, Src};
use uam_types::Stage;

use super::{Channels, Converter, channels};
use crate::build::Build;
use crate::{Error, tables};

const F32: DataType = DataType::F32;
const U32: DataType = DataType::U32;

/// An operand and its component.
type Component = (usize, usize);

impl Converter<'_> {
    fn texture_target(&self) -> TexTarget {
        let texture = self.insn.texture.as_ref();
        texture.map_or(TexTarget::D2, |t| tables::tex_target(t.target))
    }

    fn image_target(&self) -> TexTarget {
        let target = self.insn.memory.unwrap_or_default().target;
        tables::tex_target(target)
    }

    /// Sets the results and the mask of a texture instruction.
    fn set_results(&mut self, insn: InsnId, dst: &Channels) {
        let mut mask = 0;
        for (d, (c, value)) in channels(dst).enumerate() {
            self.prog.set_def(insn, d, value);
            mask |= 1 << c;
        }
        self.tex(insn).mask = mask;
    }

    /// Sets the texture to operand `r`. Its register, if it is indexed, becomes operand `s`.
    #[doc(alias = "setTexRS")]
    fn set_texture(
        &mut self,
        insn: InsnId,
        s: usize,
        r: usize,
        sampler: bool,
    ) -> Result<(), Error> {
        let src = self.src(r)?;
        let target = self.texture_target();
        self.tex(insn).target = target;
        if src.file != File::Sampler {
            let tex = self.tex(insn);
            tex.r_indirect_src = s as i8;
            tex.r = 0xff;
            tex.s = 0x1f;
            tex.bindless = true;
            let handle = self.fetch(r, 0)?;
            self.prog.set_src(insn, s, handle);
            return Ok(());
        }
        self.tex(insn).r = src.index as u16;
        if sampler {
            self.tex(insn).s = src.index as u16;
        }
        if let Some(indirect) = &src.indirect {
            let index = self.fetch_indirect(indirect)?;
            self.tex(insn).r_indirect_src = s as i8;
            self.prog.set_src(insn, s, index);
            if sampler {
                let index = self.fetch_indirect(indirect)?;
                self.tex(insn).s_indirect_src = s as i8 + 1;
                self.prog.set_src(insn, s + 1, index);
            }
        }
        Ok(())
    }

    fn set_offsets(&mut self, insn: InsnId) -> Result<(), Error> {
        let texture = self.insn.texture.as_ref();
        let offsets = texture.map_or(&[][..], |texture| &texture.offsets);
        self.tex(insn).use_offsets = offsets.len() as i8;
        for (n, offset) in offsets.iter().enumerate() {
            for c in 0..3 {
                let value = self.fetch_register(&tables::offset_src(offset), c, None)?;
                self.prog.set_offset(insn, n, c, value);
            }
        }
        Ok(())
    }

    #[doc(alias = "handleTXQ")]
    pub(super) fn texture_query(&mut self, dst: &Channels) -> Result<(), Error> {
        let insn = self.prog.new_tex(Op::Txq);
        if self.insn.opcode == Opcode::Txqs {
            // The number of samples is the third component of this query.
            self.tex(insn).query = TexQuery::Type;
            self.set_results(insn, &[None, None, dst[0], None]);
            self.prog.set_src(insn, 0, self.zero);
            self.set_texture(insn, 1, 0, false)?;
        } else {
            self.set_results(insn, dst);
            let level = self.fetch(0, 0)?;
            self.prog.set_src(insn, 0, level);
            self.set_texture(insn, 1, 1, false)?;
        }
        self.prog.insert_tail(self.bld.bb(), insn);
        Ok(())
    }

    /// Divides coordinates by the last one. The hardware does it for interpolated inputs.
    #[doc(alias = "loadProjTexCoords")]
    fn project(&mut self, coords: &mut [ValueId]) -> Result<(), Error> {
        let mut divisor = self.fetch(0, 3)?;
        let bb = self.bld.bb();
        if let Some(insn) = self.unique_insn_with_op(divisor, Op::Pinterp) {
            let copy = self.prog.clone_insn_forward(insn);
            self.prog.insert_tail(bb, copy);
            self.prog[copy].op = Op::Linterp;
            self.prog[copy].ipa = interp::LINEAR | self.prog[copy].sample_mode();
            self.prog.set_src(copy, 1, None);
            divisor = self.prog[copy].def(0).unwrap_or(divisor);
        }
        let factor = self.ssa();
        self.op1(Op::Rcp, F32, factor, divisor);
        let mut rest = Vec::new();
        for coord in coords {
            let Some(insn) = self.unique_insn_with_op(*coord, Op::Pinterp) else {
                rest.push(coord);
                continue;
            };
            let copy = self.prog.clone_insn_forward(insn);
            self.prog.insert_tail(bb, copy);
            self.prog[copy].ipa = interp::PERSPECTIVE | self.prog[copy].sample_mode();
            self.prog.set_src(copy, 1, factor);
            *coord = self.prog[copy].def(0).unwrap_or(*coord);
        }
        if rest.is_empty() {
            return Ok(());
        }
        let factor = self.ssa();
        let divisor = self.fetch(0, 3)?;
        self.op1(Op::Rcp, F32, factor, divisor);
        for coord in rest {
            let product = self.ssa();
            self.op2(Op::Mul, F32, product, *coord, factor);
            *coord = product;
        }
        Ok(())
    }

    fn unique_insn_with_op(&self, value: ValueId, op: Op) -> Option<InsnId> {
        let insn = self.prog.unique_insn(value)?;
        (self.prog[insn].op == op).then_some(insn)
    }

    /// Reads a texture, which is operand `r`. The derivatives are in the operands in `gradients`.
    #[doc(alias = "handleTEX")]
    pub(super) fn texture(
        &mut self,
        dst: &Channels,
        r: usize,
        lod: Component,
        compare: Option<Component>,
        gradients: Option<[usize; 2]>,
    ) -> Result<(), Error> {
        let opcode = self.insn.opcode;
        let op = tables::operation(opcode);
        let insn = self.prog.new_tex(op);
        let target = self.texture_target();
        let mut srcs = Vec::new();
        for c in 0..target.arg_count() {
            srcs.push(self.fetch(0, c)?);
        }
        let level = match op {
            _ if opcode == Opcode::TexLz => Some(self.load_imm(0)),
            Op::Txl | Op::Txb => Some(self.fetch(lod.0, lod.1)?),
            _ => None,
        };
        let mut reference = None;
        if opcode == Opcode::Tg4 && target == TexTarget::CubeArrayShadow {
            reference = Some(self.fetch(1, 0)?);
        } else if target.is_shadow() {
            let (s, c) = compare.unwrap_or((0, target.arg_count().max(2)));
            reference = Some(self.fetch(s, c & 3)?);
        }
        if let Some([x, y]) = gradients {
            for c in 0..target.dim() + usize::from(target.is_cube()) {
                let value = self.fetch(x, c)?;
                self.prog.set_dpdx(insn, c, value);
                let value = self.fetch(y, c)?;
                self.prog.set_dpdy(insn, c, value);
            }
        }
        if opcode == Opcode::Txp && !target.is_cube() && !target.is_array() {
            srcs.extend(reference);
            self.project(&mut srcs)?;
            if reference.is_some() {
                reference = srcs.pop();
            }
        }
        self.set_results(insn, dst);
        srcs.extend(level);
        srcs.extend(reference);
        for (s, &src) in srcs.iter().enumerate() {
            self.prog.set_src(insn, s, src);
        }
        self.set_texture(insn, srcs.len(), r, true)?;
        // There are no derivatives outside of fragment shaders.
        if self.prog.stage != Stage::Fragment
            && matches!(opcode, Opcode::Tex | Opcode::Tex2 | Opcode::Txp)
        {
            self.tex(insn).level_zero = true;
        }
        if opcode == Opcode::Tg4 && !target.is_shadow() {
            self.tex(insn).gather_comp = self.immediate(self.src(1)?, 0)? as u8;
        }
        self.set_offsets(insn)?;
        self.prog.insert_tail(self.bld.bb(), insn);
        Ok(())
    }

    /// Reads one texel.
    #[doc(alias = "handleTXF")]
    pub(super) fn texel(&mut self, dst: &Channels) -> Result<(), Error> {
        let insn = self.prog.new_tex(Op::Txf);
        let target = self.texture_target();
        self.tex(insn).target = target;
        self.tex(insn).level_zero = target.is_ms();
        self.set_results(insn, dst);
        let count = target.arg_count() - usize::from(target.is_ms());
        for c in 0..count {
            let coord = self.fetch(0, c)?;
            self.prog.set_src(insn, c, coord);
        }
        let level = if !target.is_ms() && self.insn.opcode == Opcode::TxfLz {
            self.load_imm(0)
        } else {
            self.fetch(0, 3)?
        };
        self.prog.set_src(insn, count, level);
        self.set_texture(insn, count + 1, 1, false)?;
        self.set_offsets(insn)?;
        self.prog.insert_tail(self.bld.bb(), insn);
        Ok(())
    }

    /// Reads what the framebuffer has at the place of the fragment. The original reads it from a
    /// texture that the driver binds.
    #[doc(alias = "handleFBFETCH")]
    pub(super) fn framebuffer_texel(&mut self, dst: &Channels) {
        let insn = self.prog.new_tex(Op::Txf);
        let tex = self.tex(insn);
        tex.target = TexTarget::D2MsArray;
        tex.level_zero = true;
        (tex.r, tex.s) = (u16::MAX, u16::MAX);
        self.set_results(insn, dst);
        let coords = [
            (F32, SysVal::Position, 0),
            (F32, SysVal::Position, 1),
            (U32, SysVal::Layer, 0),
            (U32, SysVal::SampleIndex, 0),
        ];
        let coords = coords.map(|(ty, sv, index)| {
            let value = self.scratch();
            let symbol = self.sysval(sv, index);
            self.op1(Op::Rdsv, ty, value, symbol);
            value
        });
        for &value in &coords[..2] {
            let cvt = self.cvt(U32, value, F32, value);
            self.prog[cvt].rnd = RoundMode::Z;
        }
        for (s, value) in coords.into_iter().enumerate() {
            self.prog.set_src(insn, s, value);
        }
        self.prog.insert_tail(self.bld.bb(), insn);
    }

    #[doc(alias = "getImageCoords")]
    fn image_coords(&mut self, s: usize) -> Result<Vec<Option<ValueId>>, Error> {
        let target = self.image_target();
        let count = target.dim() + usize::from(target.is_array() || target.is_cube());
        let sample = target.is_ms().then_some(3);
        let components = (0..count).chain(sample);
        components.map(|c| self.fetch(s, c).map(Some)).collect()
    }

    /// Sets the image that an instruction accesses.
    fn set_image(&mut self, insn: InsnId, image: &Src, index: Option<ValueId>) {
        let format = self.insn.memory.unwrap_or_default().format;
        let bindless = image.file != File::Image;
        let tex = self.tex(insn);
        tex.format = Some(tables::image_format(format));
        tex.bindless = bindless;
        if !bindless {
            tex.r = image.index as u16;
        }
        if index.is_some() {
            self.prog.set_indirect_r(insn, index);
        }
    }

    fn fetch_optional(&mut self, indirect: Option<&Indirect>) -> Result<Option<ValueId>, Error> {
        indirect.map(|i| self.fetch_indirect(i)).transpose()
    }

    #[doc(alias = "handleLOAD")]
    pub(super) fn load(&mut self, dst: &mut Channels) -> Result<(), Error> {
        let memory = self.src(0)?;
        let index = self.fetch_optional(memory.indirect.as_ref())?;
        if matches!(memory.file, File::Buffer | File::Memory) {
            let atomic = memory.file == File::Buffer
                && self.code.buffer_atomics.get(memory.index as usize) == Some(&true);
            for (c, dst) in channels(dst) {
                let offset = u32::from(memory.swizzle[c]) * 4;
                let (symbol, address) =
                    self.memory_operand((memory.file, memory.index), 1, c, offset)?;
                let bld = &mut self.bld;
                let insn = bld.mk_load(self.prog, U32, dst, symbol, address);
                self.prog[insn].cache = if atomic {
                    CacheMode::Cg
                } else {
                    tables::cache_mode(self.insn)
                };
                if index.is_some() {
                    self.prog.set_indirect(insn, 0, 1, index);
                }
            }
            return Ok(());
        }
        let coords = self.image_coords(1)?;
        let mut defs = *dst;
        for (c, def) in defs.iter_mut().enumerate() {
            if def.is_none() || usize::from(memory.swizzle[c]) != c {
                *def = Some(self.scratch());
            }
        }
        let index = if memory.file == File::Image {
            index
        } else {
            Some(self.fetch(0, 0)?)
        };
        let target = self.image_target();
        let bld = &mut self.bld;
        let insn = bld.mk_tex(self.prog, Op::Suldp, target, 0, 0, &defs, &coords);
        self.tex(insn).mask = self.dst()?.write_mask;
        self.prog[insn].cache = tables::cache_mode(self.insn);
        self.set_image(insn, memory, index);
        for (c, dst) in channels(dst) {
            if defs[c] != Some(dst)
                && let Some(value) = defs[usize::from(memory.swizzle[c])]
            {
                self.mov(dst, value);
            }
        }
        Ok(())
    }

    /// The symbol for an access with the offset in operand `s`, and the address that is added.
    fn memory_operand(
        &mut self,
        (file, index): (File, i16),
        s: usize,
        c: usize,
        offset: u32,
    ) -> Result<(ValueId, Option<ValueId>), Error> {
        let src = self.src(s)?;
        if src.file == File::Immediate {
            let offset = self.immediate(src, 0)?.wrapping_add(offset);
            return Ok((self.symbol(file, index, -1, c, offset)?, None));
        }
        let address = self.fetch(s, 0)?;
        Ok((self.symbol(file, index, -1, c, offset)?, Some(address)))
    }

    #[doc(alias = "handleSTORE")]
    pub(super) fn store_memory(&mut self) -> Result<(), Error> {
        let memory = self.dst()?;
        let index = self.fetch_optional(memory.indirect.as_ref())?;
        let written = (0..4).filter(|c| memory.write_mask & 1 << c != 0);
        if matches!(memory.file, File::Buffer | File::Memory) {
            for c in written {
                let place = (memory.file, memory.index);
                let (symbol, address) = self.memory_operand(place, 0, c, 4 * c as u32)?;
                let value = self.fetch(1, c)?;
                let bld = &mut self.bld;
                let insn = bld.mk_store(self.prog, Op::Store, U32, symbol, address, value);
                self.prog[insn].cache = tables::cache_mode(self.insn);
                if index.is_some() {
                    self.prog.set_indirect(insn, 0, 1, index);
                }
            }
            return Ok(());
        }
        let mut srcs = self.image_coords(0)?;
        for c in written {
            srcs.push(Some(self.fetch(1, c)?));
        }
        let image = Src {
            file: memory.file,
            index: memory.index,
            swizzle: [0, 1, 2, 3],
            indirect: memory.indirect,
            dimension: memory.dimension,
            ..Src::default()
        };
        let index = if image.file == File::Image {
            index
        } else {
            Some(self.fetch_operand(&image, 0, 0)?)
        };
        let target = self.image_target();
        let bld = &mut self.bld;
        let insn = bld.mk_tex(self.prog, Op::Sustp, target, 0, 0, &[], &srcs);
        self.tex(insn).mask = memory.write_mask;
        self.prog[insn].cache = tables::cache_mode(self.insn);
        self.set_image(insn, &image, index);
        Ok(())
    }

    #[doc(alias = "handleATOM")]
    pub(super) fn atomic(
        &mut self,
        dst: &mut Channels,
        ty: DataType,
        sub_op: u16,
    ) -> Result<(), Error> {
        let memory = self.src(0)?;
        let result = self.scratch();
        let index = self.fetch_optional(memory.indirect.as_ref())?;
        if matches!(memory.file, File::Buffer | File::Memory) {
            for (c, _) in channels(dst) {
                let address = self.fetch(1, c)?;
                let offset = self.src(1)?;
                let constant = offset.file == File::Immediate;
                let offset = if constant {
                    self.immediate(offset, c)?
                } else {
                    0
                };
                let symbol = self.symbol(memory.file, memory.index, -1, c, offset)?;
                let value = self.fetch(2, c)?;
                let insn = if sub_op == sub_op::ATOM_CAS {
                    let new = self.fetch(3, c)?;
                    self.op3(Op::Atom, ty, result, symbol, value, new)
                } else {
                    self.op2(Op::Atom, ty, result, symbol, value)
                };
                if !constant {
                    self.prog.set_indirect(insn, 0, 0, address);
                }
                if index.is_some() {
                    self.prog.set_indirect(insn, 0, 1, index);
                }
                self.prog[insn].sub_op = sub_op;
            }
        } else {
            let mut srcs = self.image_coords(1)?;
            srcs.push(Some(self.fetch(2, 0)?));
            if sub_op == sub_op::ATOM_CAS {
                srcs.push(Some(self.fetch(3, 0)?));
            }
            let index = if memory.file == File::Image {
                index
            } else {
                Some(self.fetch(0, 0)?)
            };
            let target = self.image_target();
            let bld = &mut self.bld;
            let insn = bld.mk_tex(self.prog, Op::Suredp, target, 0, 0, &[Some(result)], &srcs);
            self.prog[insn].sub_op = sub_op;
            self.prog[insn].set_type(ty, ty);
            self.tex(insn).mask = 1;
            self.set_image(insn, memory, index);
        }
        for value in dst.iter_mut().flatten() {
            *value = result;
        }
        Ok(())
    }

    /// Reads the size of a buffer or image.
    pub(super) fn size_query(&mut self, dst: &Channels) -> Result<(), Error> {
        let memory = self.src(0)?;
        let indirect = memory.indirect.as_ref();
        if memory.file == File::Buffer {
            let index = self.fetch_optional(indirect)?;
            let symbol = self.symbol(File::Buffer, memory.index, -1, 0, 0)?;
            let insn = self.op1(Op::Bufq, U32, dst[0], symbol);
            if index.is_some() {
                self.prog.set_indirect(insn, 0, 1, index);
            }
            return Ok(());
        }
        let insn = self.prog.new_tex(Op::Suq);
        self.set_results(insn, dst);
        let index = if memory.file == File::Image {
            self.tex(insn).r = memory.index as u16;
            self.fetch_optional(indirect)?
        } else {
            self.tex(insn).bindless = true;
            Some(self.fetch(0, 0)?)
        };
        self.prog.set_indirect_r(insn, index);
        let target = self.image_target();
        self.tex(insn).target = target;
        self.prog.insert_tail(self.bld.bb(), insn);
        Ok(())
    }

    /// Reads an input of a fragment shader at another place of the pixel.
    #[doc(alias = "handleINTERP")]
    pub(super) fn interpolate_at(&mut self, dst: &Channels) -> Result<(), Error> {
        let src = self.src(0)?;
        let mut symbols = [None; 4];
        let mut address = None;
        let (mut op, mut mode) = (Op::Nop, 0);
        if src.file == File::Input {
            let index = self.fetch_optional(src.indirect.as_ref())?;
            address = self.shift_address(index);
            let input = self.driver().inputs.get(src.index as usize);
            let input = input.ok_or(Error::Malformed("an input is not declared"))?;
            (op, mode) = if input.linear {
                (Op::Linterp, interp::LINEAR)
            } else {
                (Op::Pinterp, interp::PERSPECTIVE)
            };
        } else {
            const NO_INPUT: Error = Error::Malformed("only an input can be interpolated");
            if src.indirect.is_some() {
                return Err(NO_INPUT);
            }
            for (c, _) in channels(dst) {
                let value = self.fetch(0, c)?;
                let mut insn = self.prog[value].insn().ok_or(NO_INPUT)?;
                while self.prog[insn].op == Op::Mov {
                    let from = self.prog[insn].src(0).ok_or(NO_INPUT)?;
                    insn = self.prog[from].insn().ok_or(NO_INPUT)?;
                }
                let read = &self.prog[insn];
                if !matches!(read.op, Op::Linterp | Op::Pinterp) {
                    return Err(NO_INPUT);
                }
                symbols[c] = read.src(0);
                (op, mode) = (read.op, read.ipa);
                address = read.indirect(0, 0);
            }
        }
        let mut offset = None;
        match self.insn.opcode {
            Opcode::InterpCentroid => mode |= interp::CENTROID,
            Opcode::InterpSample => {
                let place = self.scratch();
                let sample = self.fetch(1, 0)?;
                let insn = self.op1(Op::Pixld, U32, place, sample);
                self.prog[insn].sub_op = sub_op::PIXLD_OFFSET;
                mode |= interp::OFFSET;
                offset = Some(place);
            }
            _ => {
                let mut offsets = [self.zero; 2];
                for (c, offset) in offsets.iter_mut().enumerate() {
                    let value = self.scratch();
                    *offset = value;
                    let src = self.fetch(1, c)?;
                    // The hardware takes numbers from -8 to 7 in units of 1/16.
                    let limit = self.load_imm_f32(0.4375);
                    self.op2(Op::Min, F32, value, src, limit);
                    let limit = self.load_imm_f32(-0.5);
                    self.op2(Op::Max, F32, value, value, limit);
                    let factor = self.load_imm_f32(4096.0);
                    self.op2(Op::Mul, F32, value, value, factor);
                    self.cvt(DataType::S32, value, F32, value);
                }
                let place = self.scratch();
                let [x, y] = offsets;
                self.op3(Op::Insbf, U32, place, y, 0x1010, x);
                mode |= interp::OFFSET;
                offset = Some(place);
            }
        }
        let mut w = None;
        if op == Op::Pinterp {
            w = self.frag_w;
            if let Some(offset) = offset {
                let value = self.ssa();
                let position = self.sysval(SysVal::Position, 3);
                self.op2(Op::Rdsv, F32, value, position, offset);
                self.op1(Op::Rcp, F32, value, value);
                w = Some(value);
            }
        }
        for (c, dst) in channels(dst) {
            let symbol = match symbols[c] {
                Some(symbol) => symbol,
                None => self.src_symbol(src, c)?,
            };
            let insn = self.op1(op, F32, dst, symbol);
            for (s, src) in w.into_iter().chain(offset).enumerate() {
                self.prog.set_src(insn, s + 1, src);
            }
            if address.is_some() {
                self.prog.set_indirect(insn, 0, 0, address);
            }
            self.prog[insn].ipa = mode;
        }
        Ok(())
    }
}
