// SPDX-License-Identifier: MIT
// Copyright (C) 1999-2008  Brian Paul   All Rights Reserved.

use uam_ir::{Block, Ir, StageInfo};
use uam_types::{DepthLayout, Stage, Type};

/// A linked shader with everything that the outside has to know about it.
#[doc(alias = "gl_shader_program")]
#[doc(alias = "gl_linked_shader")]
#[doc(alias = "gl_program")]
#[derive(Clone, Debug)]
pub struct Program {
    pub stage: Stage,
    pub version: u32,
    pub is_es: bool,
    pub ir: Ir,
    /// With the defaults for what the shader does not say.
    pub info: StageInfo,
    pub early_fragment_tests: bool,
    pub depth_layout: DepthLayout,
    /// A bit for each equation of `blend_support`.
    pub blend_support: u32,
    /// The size of the shared variables of a compute shader in bytes.
    pub shared_size: u32,
    pub uniform_blocks: Vec<Block>,
    pub storage_blocks: Vec<Block>,
    /// The parts of all uniforms and blocks. The location of a uniform that is in no block is the
    /// index of its first part.
    pub uniforms: Vec<Uniform>,
    pub num_textures: u32,
    pub num_images: u32,
    /// The binding of each sampler, by [`Uniform::opaque_index`].
    #[doc(alias = "SamplerUnits")]
    pub sampler_units: [u8; 32],
    #[doc(alias = "ImageUnits")]
    pub image_units: [u8; 32],
    /// Elements of `gl_ClipDistance`, 0 if the shader does not write it.
    pub clip_distance_array_size: u32,
    /// Elements of `gl_CullDistance`, 0 if the shader does not write it.
    pub cull_distance_array_size: u32,
    pub layer_viewport_relative: bool,
}

/// A uniform, or a part of one that is a structure or an array of arrays.
#[doc(alias = "gl_uniform_storage")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uniform {
    pub name: String,
    /// The type of the elements if it is an array.
    pub ty: Type,
    /// 0 if it is no array.
    pub array_elements: u32,
    /// The number of the first sampler, image or subroutine.
    #[doc(alias = "gl_opaque_uniform_index")]
    pub opaque_index: Option<u8>,
    /// Whether it is a part of a block.
    pub in_block: bool,
}
