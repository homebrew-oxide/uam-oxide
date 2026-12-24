// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain
// Copyright © 2017 Gert Wollny

use uam_tgsi::{Format, Opcode, ReturnType, Target};
use uam_types::{BaseType, SamplerDim, Type};

use crate::reg::{Dst, Src};

/// An instruction with the registers of the visitor.
#[doc(alias = "glsl_to_tgsi_instruction")]
#[derive(Clone, Debug)]
pub struct Instruction {
    pub op: Opcode,
    pub dst: Dst,
    pub src: [Src; 4],
    pub precise: bool,
    pub saturate: bool,
    /// One of the instructions that work on one 64-bit number of a vector each.
    pub is_64bit_expanded: bool,
    /// The sampler, image or buffer.
    pub resource: Src,
    /// The samplers or images that `resource` can be, as the first one and their number.
    pub resource_range: (u32, u32),
    pub target: Target,
    pub return_type: ReturnType,
    pub offsets: Vec<Src>,
    pub format: Format,
    /// Bits of [`uam_tgsi::memory`].
    pub access: u8,
    pub read_only: bool,
    /// The components of the result that nobody reads.
    pub dead_mask: u8,
}

impl Instruction {
    pub fn new(op: Opcode, dst: Dst, src: [Src; 4], precise: bool) -> Self {
        Self {
            op,
            dst,
            src,
            precise,
            saturate: false,
            is_64bit_expanded: false,
            resource: Src::default(),
            resource_range: (0, 0),
            target: Target::D2Msaa,
            return_type: ReturnType::Float,
            offsets: Vec::new(),
            format: Format::None,
            access: 0,
            read_only: false,
            dead_mask: 0,
        }
    }

    /// The operands without the resource.
    #[doc(alias = "num_inst_src_regs")]
    pub fn sources(&self) -> &[Src] {
        &self.src[..source_count(self.op)]
    }

    #[doc(alias = "num_inst_dst_regs")]
    pub fn has_dst(&self) -> bool {
        self.op.info().num_dst > 0
    }

    /// All registers with a value that the instruction reads or gets an address from.
    pub fn for_each_source(&mut self, mut f: impl FnMut(&mut Src)) {
        let mut with_addresses = |src: &mut Src| {
            f(src);
            src.reladdr.as_deref_mut().map(&mut f);
            src.reladdr2.as_deref_mut().map(&mut f);
        };
        let count = source_count(self.op);
        self.src[..count].iter_mut().for_each(&mut with_addresses);
        self.offsets.iter_mut().for_each(&mut with_addresses);
        with_addresses(&mut self.resource);
        if self.op.info().num_dst > 0 {
            self.dst.reladdr.as_deref_mut().map(&mut f);
            self.dst.reladdr2.as_deref_mut().map(&mut f);
        }
    }
}

fn source_count(op: Opcode) -> usize {
    let info = op.info();
    let resource = info.is_tex || has_resource(op);
    usize::from(info.num_src) - usize::from(resource)
}

/// Whether the first operand of an instruction is an image or a buffer.
#[doc(alias = "is_resource_instruction")]
pub fn has_resource(op: Opcode) -> bool {
    matches!(
        op,
        Opcode::Resq
            | Opcode::Load
            | Opcode::Atomuadd
            | Opcode::Atomxchg
            | Opcode::Atomcas
            | Opcode::Atomand
            | Opcode::Atomor
            | Opcode::Atomxor
            | Opcode::Atomumin
            | Opcode::Atomumax
            | Opcode::Atomimin
            | Opcode::Atomimax
            | Opcode::Atomfadd
            | Opcode::Img2hnd
    )
}

/// What a sampler or image, or an array of them, reads.
#[doc(alias = "sampler_index")]
#[doc(alias = "st_translate_texture_target")]
pub fn texture_target(ty: Type, shadow: bool) -> Target {
    let ty = ty.element().unwrap_or(ty);
    match (ty.sampler_dim, ty.sampler_array, shadow) {
        (SamplerDim::D1, false, false) => Target::D1,
        (SamplerDim::D1, false, true) => Target::Shadow1D,
        (SamplerDim::D1, true, false) => Target::D1Array,
        (SamplerDim::D1, true, true) => Target::Shadow1DArray,
        (SamplerDim::D2, false, true) => Target::Shadow2D,
        (SamplerDim::D2, true, false) => Target::D2Array,
        (SamplerDim::D2, true, true) => Target::Shadow2DArray,
        (SamplerDim::D2, false, false) | (SamplerDim::External, ..) => Target::D2,
        (SamplerDim::D3, ..) => Target::D3,
        (SamplerDim::Cube, false, false) => Target::Cube,
        (SamplerDim::Cube, false, true) => Target::ShadowCube,
        (SamplerDim::Cube, true, false) => Target::CubeArray,
        (SamplerDim::Cube, true, true) => Target::ShadowCubeArray,
        (SamplerDim::Rect, _, false) => Target::Rect,
        (SamplerDim::Rect, _, true) => Target::ShadowRect,
        (SamplerDim::Ms, false, _) => Target::D2Msaa,
        (SamplerDim::Ms, true, _) => Target::D2ArrayMsaa,
        (SamplerDim::Buf | SamplerDim::Subpass | SamplerDim::SubpassMs, ..) => Target::Buffer,
    }
}

#[doc(alias = "st_translate_texture_type")]
pub fn return_type(ty: BaseType) -> ReturnType {
    match ty {
        BaseType::Int => ReturnType::Sint,
        BaseType::Uint => ReturnType::Uint,
        BaseType::Float => ReturnType::Float,
        _ => ReturnType::Unknown,
    }
}
