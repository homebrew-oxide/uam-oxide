// SPDX-License-Identifier: MIT
// Copyright (C) 1999-2008  Brian Paul   All Rights Reserved.

use uam_types::Stage;

use crate::Ir;

/// What the layout qualifiers of one kind of shader say. Numbers are -1 if the shader does not say
/// anything, and primitives and orders are numbers of OpenGL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageInfo {
    /// Vertex and fragment shaders.
    None,
    TessCtrl {
        vertices_out: i32,
    },
    TessEval {
        primitive_mode: i32,
        /// Number of a [`uam_types::TessSpacing`].
        spacing: i32,
        vertex_order: i32,
        point_mode: i32,
    },
    Geometry {
        vertices_out: i32,
        invocations: i32,
        input_type: i32,
        output_type: i32,
    },
    Compute {
        local_size: [u32; 3],
        local_size_variable: bool,
    },
}

/// A shader behind the front end.
#[doc(alias = "gl_shader")]
#[derive(Clone, Debug)]
pub struct Shader {
    pub stage: Stage,
    pub version: u32,
    pub is_es: bool,
    pub info_log: String,
    pub blend_support: u32,
    pub early_fragment_tests: bool,
    pub arb_fragment_coord_conventions_enable: bool,
    pub redeclares_gl_fragcoord: bool,
    pub uses_gl_fragcoord: bool,
    pub post_depth_coverage: bool,
    pub pixel_interlock_ordered: bool,
    pub pixel_interlock_unordered: bool,
    pub sample_interlock_ordered: bool,
    pub sample_interlock_unordered: bool,
    pub inner_coverage: bool,
    pub origin_upper_left: bool,
    pub pixel_center_integer: bool,
    pub bindless_sampler: bool,
    pub bindless_image: bool,
    pub bound_sampler: bool,
    pub bound_image: bool,
    pub redeclares_gl_layer: bool,
    pub layer_viewport_relative: bool,
    pub transform_feedback_buffer_stride: [u32; 4],
    pub info: StageInfo,
    pub ir: Ir,
}

impl Shader {
    pub fn new(stage: Stage, ir: Ir) -> Self {
        Self {
            stage,
            version: 0,
            is_es: false,
            info_log: String::new(),
            blend_support: 0,
            early_fragment_tests: false,
            arb_fragment_coord_conventions_enable: false,
            redeclares_gl_fragcoord: false,
            uses_gl_fragcoord: false,
            post_depth_coverage: false,
            pixel_interlock_ordered: false,
            pixel_interlock_unordered: false,
            sample_interlock_ordered: false,
            sample_interlock_unordered: false,
            inner_coverage: false,
            origin_upper_left: false,
            pixel_center_integer: false,
            bindless_sampler: false,
            bindless_image: false,
            bound_sampler: false,
            bound_image: false,
            redeclares_gl_layer: false,
            layer_viewport_relative: false,
            transform_feedback_buffer_stride: [0; 4],
            info: StageInfo::None,
            ir,
        }
    }
}

/// A uniform block or a shader storage block behind the linker. An array of blocks has one of these
/// for each element.
#[doc(alias = "gl_uniform_block")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// With the index if it is an element of an array, like `Lights[1]`.
    pub name: String,
    /// The members up to those that are no structures and no arrays of arrays. The location of a
    /// variable in a block is an index into this.
    pub members: Vec<BlockMember>,
    pub binding: u32,
    /// In bytes, a multiple of 16. An unsized array counts with one element.
    pub size: u32,
}

#[doc(alias = "gl_uniform_buffer_variable")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockMember {
    /// Like `Lights[1].color` for an instance of a block, else without the name of the block.
    pub name: String,
    /// In bytes from the start of the block.
    pub offset: u32,
}
