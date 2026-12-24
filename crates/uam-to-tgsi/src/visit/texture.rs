// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::{LodInfo, Rvalue, Texture, TextureOp};
use uam_tgsi::{Opcode, mask};
use uam_types::{SamplerDim, Type};

use super::Visitor;
use crate::Error;
use crate::inst::{return_type, texture_target};
use crate::reg::{Dst, File, Src, Swizzle};

/// How many offsets a gather can have, one for each texel.
#[doc(alias = "MAX_GLSL_TEXTURE_OFFSET")]
const MAX_OFFSETS: usize = 4;

impl Visitor<'_> {
    pub(super) fn texture(&mut self, texture: &Texture) -> Result<Src, Error> {
        let sampler_type = texture.sampler.ty();
        let is_cube = sampler_type.sampler_dim == SamplerDim::Cube;
        let is_cube_array = is_cube && sampler_type.sampler_array;
        let is_cube_shadow = is_cube && sampler_type.sampler_shadow;
        let comparator = texture.shadow_comparator.as_ref();
        let mask_of = |ty: Type| (1u8 << ty.vector_elements.min(4)) - 1;

        let mut coordinate = Src::default();
        if let Some(value) = &texture.coordinate {
            let src = self.value(value)?;
            coordinate = self.temporary(Type::VEC4)?;
            let dst = Dst::from(coordinate.clone()).masked(mask_of(value.ty()));
            self.emit(Opcode::Mov, dst, [src])?;
        }
        let projector = match &texture.projector {
            Some(value) => Some(self.value(value)?),
            None => None,
        };
        let result = self.temporary(texture.ty)?;
        let mut dst = Dst::from(result.clone()).masked(mask_of(texture.ty));

        let mut lod = Src::default();
        let mut gradient = [Src::default(), Src::default()];
        let mut levels = None;
        let info = match &texture.lod_info {
            LodInfo::Lod(value) => Some(value),
            _ => None,
        };
        let is_base_level = info.is_some_and(Rvalue::is_zero);
        let mut op = match texture.op {
            TextureOp::Tex if is_cube_array && comparator.is_some() => Opcode::Tex2,
            TextureOp::Tex => Opcode::Tex,
            TextureOp::Txb if is_cube_array || is_cube_shadow => Opcode::Txb2,
            TextureOp::Txb => Opcode::Txb,
            TextureOp::Txl if is_base_level => Opcode::TexLz,
            TextureOp::Txl if is_cube_array => Opcode::Txl2,
            TextureOp::Txl => Opcode::Txl,
            TextureOp::Txd => Opcode::Txd,
            TextureOp::Txf if is_base_level => Opcode::TxfLz,
            TextureOp::Txf | TextureOp::TxfMs => Opcode::Txf,
            TextureOp::Txs | TextureOp::QueryLevels => Opcode::Txq,
            TextureOp::Lod => Opcode::Lodq,
            TextureOp::Tg4 => Opcode::Tg4,
            TextureOp::TextureSamples => Opcode::Txqs,
            TextureOp::SamplesIdentical => return Err(Error::Invalid("texture operation")),
        };
        match &texture.lod_info {
            LodInfo::Lod(value) if !matches!(op, Opcode::TexLz | Opcode::TxfLz) => {
                lod = self.value(value)?;
            }
            LodInfo::Grad(x, y) => gradient = [self.value(x)?, self.value(y)?],
            _ => {}
        }
        if texture.op == TextureOp::QueryLevels {
            lod = Src::undefined();
            levels = Some(self.temporary(texture.ty)?);
        }
        let offsets = self.offsets(texture)?;

        let coordinate_dst = Dst::from(coordinate.clone());
        if let Some(projector) = projector {
            let w = coordinate_dst.clone().masked(mask::W);
            if op == Opcode::Tex {
                self.emit(Opcode::Mov, w, [projector])?;
                op = Opcode::Txp;
            } else {
                self.emit(Opcode::Rcp, w, [projector])?;
                let mut projected = coordinate.clone();
                if let Some(comparator) = comparator {
                    // The comparator has to be divided too.
                    let comparator = self.value(comparator)?;
                    projected = self.temporary(Type::VEC4)?;
                    let part = Dst::from(projected.clone());
                    let z = part.clone().masked(mask::Z);
                    self.emit(Opcode::Mov, z, [comparator])?;
                    let xy = part.masked(mask::XY);
                    self.emit(Opcode::Mov, xy, [coordinate.clone()])?;
                }
                let xyz = coordinate_dst.clone().masked(mask::XYZ);
                let w = coordinate.clone().swizzled(Swizzle::W);
                self.emit(Opcode::Mul, xyz, [projected, w])?;
                coordinate.swizzle = Swizzle::XYZW;
            }
        }

        let mut cube_comparator = Src::default();
        if let Some(comparator) = comparator
            && (texture.projector.is_none() || op == Opcode::Txp)
        {
            let comparator = self.value(comparator)?;
            if is_cube_array {
                cube_comparator = self.temporary(Type::FLOAT)?;
                let x = Dst::from(cube_comparator.clone()).masked(mask::X);
                self.emit(Opcode::Mov, x, [comparator])?;
            } else {
                let is_2d_array =
                    sampler_type.sampler_dim == SamplerDim::D2 && sampler_type.sampler_array;
                let component = if is_2d_array || is_cube {
                    mask::W
                } else {
                    mask::Z
                };
                let dst = coordinate_dst.clone().masked(component);
                self.emit(Opcode::Mov, dst, [comparator])?;
            }
        }
        // The level, bias or number of the sample is a part of the coordinate.
        if matches!(op, Opcode::Txl | Opcode::Txb | Opcode::Txf) {
            self.emit(Opcode::Mov, coordinate_dst.masked(mask::W), [lod.clone()])?;
        }

        let sampler = &texture.sampler;
        let var = sampler.variable_referenced();
        let var = &self.ir[var.ok_or(Error::Invalid("sampler"))?];
        let bindless = var.contains_bindless();
        let binding = self.binding(sampler, !bindless)?;
        let mut resource = self.resource(File::Sampler, &binding)?;
        let mut range = binding.range;
        if bindless {
            resource = self.value(sampler)?.swizzled(Swizzle::XYXY);
            range = (0, 0);
        }

        let index = match op {
            Opcode::Txd => {
                let [dx, dy] = gradient;
                self.emit(op, dst, [coordinate, dx, dy])?
            }
            Opcode::Txq => {
                if let Some(levels) = levels {
                    let index = self.emit(op, levels.clone().into(), [lod])?;
                    dst.write_mask = mask::X;
                    self.emit(Opcode::Mov, dst, [levels.swizzled(Swizzle::W)])?;
                    index
                } else {
                    self.emit(op, dst, [lod])?
                }
            }
            Opcode::Txqs => self.emit(op, dst, [])?,
            Opcode::Txl2 | Opcode::Txb2 => self.emit(op, dst, [coordinate, lod])?,
            Opcode::Tex2 => self.emit(op, dst, [coordinate, cube_comparator])?,
            Opcode::Tg4 if is_cube_array && comparator.is_some() => {
                self.emit(op, dst, [coordinate, cube_comparator])?
            }
            Opcode::Tg4 => self.emit(op, dst, [coordinate, lod])?,
            _ => self.emit(op, dst, [coordinate])?,
        };
        let inst = &mut self.code.instructions[index];
        inst.resource = resource;
        inst.resource_range = range;
        inst.offsets = offsets;
        inst.target = texture_target(sampler_type, comparator.is_some());
        inst.return_type = return_type(texture.ty.base);
        Ok(result)
    }

    fn offsets(&mut self, texture: &Texture) -> Result<Vec<Src>, Error> {
        let Some(value) = &texture.offset else {
            return Ok(Vec::new());
        };
        let offset = self.value(value)?;
        if texture.op != TextureOp::Tg4 {
            return Ok(vec![offset]);
        }
        let Some(ty) = value.ty().element() else {
            return Ok(vec![self.gather_offset(offset)?]);
        };
        let count = value.ty().length.min(MAX_OFFSETS as u32) as i32;
        (0..count)
            .map(|i| {
                let mut element = offset.clone().with_ty(ty.base);
                element.index += i * super::type_size(ty) as i32;
                element.swizzle = Swizzle::for_size(ty.vector_elements.into());
                self.gather_offset(element)
            })
            .collect()
    }

    /// Copies an offset that needs more than the number of a register.
    #[doc(alias = "canonicalize_gather_offset")]
    fn gather_offset(&mut self, offset: Src) -> Result<Src, Error> {
        if !offset.is_indirect() && offset.index2.is_none() && !offset.file.is_parameter() {
            return Ok(offset);
        }
        let temp = self.temporary(Type::IVEC2)?;
        let dst = Dst::from(temp.clone()).masked(mask::XY);
        self.emit(Opcode::Mov, dst, [offset])?;
        Ok(temp)
    }
}
