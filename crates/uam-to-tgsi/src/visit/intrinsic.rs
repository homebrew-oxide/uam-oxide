// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::{Call, Intrinsic, Rvalue};
use uam_tgsi::{Format, Opcode, mask, membar, memory};
use uam_types::{BaseType, SamplerDim, Type, gl};

use super::Visitor;
use super::emit::RESOURCE_ADDRESS;
use crate::Error;
use crate::inst::texture_target;
use crate::reg::{Dst, File, Src, Swizzle};

/// What an intrinsic does with a place in memory or in an image.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Load,
    Store,
    /// Changes the value and gives back the old one.
    Atomic(Opcode),
}

impl Access {
    /// `load` is the first intrinsic of its kind of memory.
    fn new(intrinsic: Intrinsic, load: Intrinsic) -> Option<Self> {
        let offset = (intrinsic as u32).checked_sub(load as u32)?;
        Some(match offset {
            0 => Self::Load,
            1 => Self::Store,
            2 => Self::Atomic(Opcode::Atomuadd),
            3 => Self::Atomic(Opcode::Atomand),
            4 => Self::Atomic(Opcode::Atomor),
            5 => Self::Atomic(Opcode::Atomxor),
            6 => Self::Atomic(Opcode::Atomimin),
            7 => Self::Atomic(Opcode::Atomimax),
            8 => Self::Atomic(Opcode::Atomxchg),
            9 => Self::Atomic(Opcode::Atomcas),
            _ => return None,
        })
    }

    fn opcode(self) -> Opcode {
        match self {
            Self::Load => Opcode::Load,
            Self::Store => Opcode::Store,
            Self::Atomic(op) => op,
        }
    }
}

impl Visitor<'_> {
    pub(super) fn call(&mut self, call: &Call) -> Result<(), Error> {
        let intrinsic = self.ir[call.callee].intrinsic;
        if let Some(access) = Access::new(intrinsic, Intrinsic::SsboLoad) {
            return self.buffer_access(call, access);
        }
        if let Some(access) = Access::new(intrinsic, Intrinsic::SharedLoad) {
            return self.shared_access(call, access);
        }
        if let Some(access) = Access::new(intrinsic, Intrinsic::ImageLoad) {
            return self.image_access(call, access);
        }
        match intrinsic {
            Intrinsic::ImageSize | Intrinsic::ImageSamples => self.image_query(call, intrinsic),
            Intrinsic::MemoryBarrier => self.memory_barrier(
                membar::SHADER_BUFFER
                    | membar::ATOMIC_BUFFER
                    | membar::SHADER_IMAGE
                    | membar::SHARED,
            ),
            Intrinsic::MemoryBarrierAtomicCounter => self.memory_barrier(membar::ATOMIC_BUFFER),
            Intrinsic::MemoryBarrierBuffer => self.memory_barrier(membar::SHADER_BUFFER),
            Intrinsic::MemoryBarrierImage => self.memory_barrier(membar::SHADER_IMAGE),
            Intrinsic::MemoryBarrierShared => self.memory_barrier(membar::SHARED),
            Intrinsic::GroupMemoryBarrier => self.memory_barrier(
                membar::SHADER_BUFFER
                    | membar::ATOMIC_BUFFER
                    | membar::SHADER_IMAGE
                    | membar::SHARED
                    | membar::THREAD_GROUP,
            ),
            Intrinsic::ShaderClock => self.generic(call, Opcode::Clock),
            Intrinsic::VoteAll => self.generic(call, Opcode::VoteAll),
            Intrinsic::VoteAny => self.generic(call, Opcode::VoteAny),
            Intrinsic::VoteEq => self.generic(call, Opcode::VoteEq),
            Intrinsic::Ballot => self.generic(call, Opcode::Ballot),
            Intrinsic::ReadFirstInvocation => self.generic(call, Opcode::ReadFirst),
            Intrinsic::ReadInvocation => self.generic(call, Opcode::ReadInvoc),
            _ => Err(Error::Invalid("function call")),
        }
    }

    /// The variable that gets the result, if there is one.
    fn returned(&mut self, call: &Call) -> Result<Option<Dst>, Error> {
        let Some(value) = &call.return_deref else {
            return Ok(None);
        };
        let write_mask = (1u8 << value.ty().vector_elements.min(4)) - 1;
        Ok(Some(Dst::from(self.value(value)?).masked(write_mask)))
    }

    #[doc(alias = "visit_generic_intrinsic")]
    fn generic(&mut self, call: &Call, op: Opcode) -> Result<(), Error> {
        let dst = self.returned(call)?.ok_or(Error::Invalid(op.name()))?;
        let mut src = [(); 4].map(|()| Src::undefined());
        for (src, value) in src.iter_mut().zip(&call.args) {
            *src = self.value(value)?;
        }
        self.emit(op, dst, src).map(|_| ())
    }

    #[doc(alias = "visit_membar_intrinsic")]
    fn memory_barrier(&mut self, bits: u32) -> Result<(), Error> {
        let bits = self.int(bits as i32)?;
        self.emit(Opcode::Membar, Dst::undefined(), [bits])?;
        Ok(())
    }

    #[doc(alias = "visit_ssbo_intrinsic")]
    fn buffer_access(&mut self, call: &Call, access: Access) -> Result<(), Error> {
        let [block, rest @ ..] = call.args.as_slice() else {
            return Err(Error::Invalid("buffer access"));
        };
        let known = block.as_constant();
        let index = known.map_or(0, |c| c.i32(0));
        let mut buffer = Src::new(File::Buffer, index, BaseType::Uint);
        if known.is_none() {
            let block = self.value(block)?;
            self.emit_address(RESOURCE_ADDRESS, block.clone())?;
            buffer.reladdr = Some(Box::new(block));
        }
        let (instructions, rest) = self.memory_access(call, access, rest)?;
        let qualifier = rest.first().and_then(Rvalue::as_constant);
        let qualifier = qualifier.map(|c| c.u32(0) as u8 & 7);
        let dst = self.code.instructions[instructions.end - 1].dst.clone();
        for inst in &mut self.code.instructions[instructions] {
            if inst.op == access.opcode() || matches!(access, Access::Atomic(_)) {
                inst.resource = buffer.clone();
                inst.access = qualifier.unwrap_or(0);
            }
        }
        if access == Access::Load && dst.ty == BaseType::Bool {
            let zero = self.int(0)?;
            self.emit(Opcode::Usne, dst.clone(), [dst.into(), zero])?;
        }
        Ok(())
    }

    #[doc(alias = "visit_shared_intrinsic")]
    fn shared_access(&mut self, call: &Call, access: Access) -> Result<(), Error> {
        let (instructions, _) = self.memory_access(call, access, &call.args)?;
        // The original does this only for the last part of a 64-bit vector.
        let last = self.code.instructions[instructions].last_mut();
        if let Some(inst) = last {
            inst.resource = Src::new(File::Memory, 0, BaseType::Uint);
        }
        Ok(())
    }

    /// Emits a load, store or atomic operation without the buffer. Returns the instructions and
    /// the arguments that are left.
    fn memory_access<'c>(
        &mut self,
        call: &Call,
        access: Access,
        args: &'c [Rvalue],
    ) -> Result<(std::ops::Range<usize>, &'c [Rvalue]), Error> {
        let invalid = Error::Invalid("memory access");
        let [offset, args @ ..] = args else {
            return Err(invalid);
        };
        let offset = self.value(offset)?;
        let dst = self.returned(call)?.unwrap_or_else(Dst::undefined);
        match access {
            Access::Load => {
                let start = self.code.instructions.len();
                let last = self.emit(Opcode::Load, dst, [offset])?;
                Ok((start..last + 1, args))
            }
            Access::Store => {
                let [value, write_mask, args @ ..] = args else {
                    return Err(invalid);
                };
                let value = self.value(value)?;
                let write_mask = write_mask.as_constant().ok_or(invalid)?.u32(0);
                let mut dst = dst.masked(write_mask as u8 & mask::XYZW);
                dst.ty = value.ty;
                let start = self.code.instructions.len();
                let last = self.emit(Opcode::Store, dst, [offset, value])?;
                Ok((start..last + 1, args))
            }
            Access::Atomic(op) => {
                let count = if op == Opcode::Atomcas { 2 } else { 1 };
                let (data, args) = args.split_at_checked(count).ok_or(invalid)?;
                let value = self.value(&data[0])?;
                let value2 = match data.get(1) {
                    Some(data) => self.value(data)?,
                    None => Src::undefined(),
                };
                let last = self.emit(op, dst, [offset, value, value2])?;
                Ok((last..last + 1, args))
            }
        }
    }

    /// The register of an image and what its instructions need besides it.
    #[doc(alias = "visit_image_intrinsic")]
    fn image(&mut self, image: &Rvalue) -> Result<Image, Error> {
        let invalid = Error::Invalid("image");
        let ir = self.ir;
        let var = &ir[image.variable_referenced().ok_or(invalid.clone())?];
        let is_bindless = var.contains_bindless();
        let mut declared = image;
        while let Rvalue::Index(index) = declared {
            declared = &index.array;
        }
        let (ty, coherent, volatile, restrict, read_only, format) = match declared {
            Rvalue::Field(field) => {
                let member = field.record.ty().members().get(field.field);
                let m = member.ok_or(invalid)?;
                (
                    m.ty,
                    m.memory_coherent,
                    m.memory_volatile,
                    m.memory_restrict,
                    m.memory_read_only,
                    m.image_format,
                )
            }
            _ => {
                let d = &var.data;
                (
                    var.ty,
                    d.memory_coherent,
                    d.memory_volatile,
                    d.memory_restrict,
                    d.memory_read_only,
                    d.image_format,
                )
            }
        };
        let binding = self.binding(image, !is_bindless)?;
        let bit = |set: bool, bit: u8| if set { bit } else { 0 };
        Ok(Image {
            ty: ty.without_array(),
            resource: self.resource(File::Image, &binding)?,
            range: binding.range,
            is_bindless,
            access: bit(coherent, memory::COHERENT)
                | bit(restrict, memory::RESTRICT)
                | bit(volatile, memory::VOLATILE),
            read_only,
            format: image_format(format),
        })
    }

    /// Reads the handle if the image has one. It is read behind the place for the result.
    fn load_handle(&mut self, image: &mut Image, value: &Rvalue) -> Result<(), Error> {
        if image.is_bindless {
            image.resource = self.value(value)?.swizzled(Swizzle::XYXY);
            image.range = (0, 0);
        }
        Ok(())
    }

    fn set_image(&mut self, index: usize, image: Image) {
        let inst = &mut self.code.instructions[index];
        inst.resource = image.resource;
        inst.resource_range = image.range;
        inst.target = texture_target(image.ty, false);
        inst.format = image.format;
        inst.read_only = image.read_only;
        inst.access = image.access;
    }

    fn image_query(&mut self, call: &Call, intrinsic: Intrinsic) -> Result<(), Error> {
        let value = call.args.first().ok_or(Error::Invalid("image"))?;
        let mut image = self.image(value)?;
        let dst = self.returned(call)?.unwrap_or_else(Dst::undefined);
        self.load_handle(&mut image, value)?;
        let index = if intrinsic == Intrinsic::ImageSize {
            self.emit(Opcode::Resq, dst.masked(mask::XYZ), [])?
        } else {
            let all = self.temporary(Type::IVEC4)?;
            let w = Dst::from(all.clone()).masked(mask::W);
            let index = self.emit(Opcode::Resq, w, [])?;
            self.emit(Opcode::Mov, dst, [all.swizzled(Swizzle::W)])?;
            index
        };
        self.set_image(index, image);
        Ok(())
    }

    fn image_access(&mut self, call: &Call, access: Access) -> Result<(), Error> {
        let [value, coordinate, rest @ ..] = call.args.as_slice() else {
            return Err(Error::Invalid("image"));
        };
        let mut rest = rest.iter();
        let mut image = self.image(value)?;
        let dst = self.returned(call)?.unwrap_or_else(Dst::undefined);
        self.load_handle(&mut image, value)?;

        let mut place = self.temporary(Type::IVEC4)?;
        let place_dst = Dst::from(place.clone());
        let components = image.ty.coordinate_components().min(3) as u8;
        let coordinate = self.value(coordinate)?;
        let used = place_dst.clone().masked((1 << components) - 1);
        self.emit(Opcode::Mov, used, [coordinate])?;
        // The components that are not used are the first one, not the last one.
        let mut swizzle = [0; 4];
        for i in 1..components {
            swizzle[usize::from(i)] = i;
        }
        if image.ty.sampler_dim == SamplerDim::Ms {
            let sample = rest.next().ok_or(Error::Invalid("image"))?;
            let sample = self.value(sample)?.swizzled(Swizzle::X);
            self.emit(Opcode::Mov, place_dst.masked(mask::W), [sample])?;
            swizzle[3] = 3;
        }
        place.swizzle = Swizzle(swizzle);
        let mut data = [Src::undefined(), Src::undefined()];
        for (data, value) in data.iter_mut().zip(rest) {
            *data = self.value(value)?;
        }
        let [data, data2] = data;
        let index = self.emit(access.opcode(), dst, [place, data, data2])?;
        if access == Access::Store {
            self.code.instructions[index].dst.write_mask = mask::XYZW;
        }
        self.set_image(index, image);
        Ok(())
    }
}

struct Image {
    ty: Type,
    resource: Src,
    range: (u32, u32),
    is_bindless: bool,
    access: u8,
    read_only: bool,
    format: Format,
}

/// The format for a number of OpenGL.
#[doc(alias = "_mesa_get_shader_image_format")]
#[doc(alias = "st_mesa_format_to_pipe_format")]
fn image_format(format: u16) -> Format {
    match format.into() {
        gl::RGBA32F => Format::R32G32B32A32Float,
        gl::RGBA16F => Format::R16G16B16A16Float,
        gl::RG32F => Format::R32G32Float,
        gl::RG16F => Format::R16G16Float,
        gl::R11F_G11F_B10F => Format::R11G11B10Float,
        gl::R32F => Format::R32Float,
        gl::R16F => Format::R16Float,
        gl::RGBA32UI => Format::R32G32B32A32Uint,
        gl::RGBA16UI => Format::R16G16B16A16Uint,
        gl::RGB10_A2UI => Format::R10G10B10A2Uint,
        gl::RGBA8UI => Format::R8G8B8A8Uint,
        gl::RG32UI => Format::R32G32Uint,
        gl::RG16UI => Format::R16G16Uint,
        gl::RG8UI => Format::R8G8Uint,
        gl::R32UI => Format::R32Uint,
        gl::R16UI => Format::R16Uint,
        gl::R8UI => Format::R8Uint,
        gl::RGBA32I => Format::R32G32B32A32Sint,
        gl::RGBA16I => Format::R16G16B16A16Sint,
        gl::RGBA8I => Format::R8G8B8A8Sint,
        gl::RG32I => Format::R32G32Sint,
        gl::RG16I => Format::R16G16Sint,
        gl::RG8I => Format::R8G8Sint,
        gl::R32I => Format::R32Sint,
        gl::R16I => Format::R16Sint,
        gl::R8I => Format::R8Sint,
        gl::RGBA16 => Format::R16G16B16A16Unorm,
        gl::RGB10_A2 => Format::R10G10B10A2Unorm,
        gl::RGBA8 => Format::R8G8B8A8Unorm,
        gl::RG16 => Format::R16G16Unorm,
        gl::RG8 => Format::R8G8Unorm,
        gl::R16 => Format::R16Unorm,
        gl::R8 => Format::R8Unorm,
        gl::RGBA16_SNORM => Format::R16G16B16A16Snorm,
        gl::RGBA8_SNORM => Format::R8G8B8A8Snorm,
        gl::RG16_SNORM => Format::R16G16Snorm,
        gl::RG8_SNORM => Format::R8G8Snorm,
        gl::R16_SNORM => Format::R16Snorm,
        gl::R8_SNORM => Format::R8Snorm,
        _ => Format::None,
    }
}
