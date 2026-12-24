// SPDX-License-Identifier: Zlib AND MIT
// Copyright (C) 2018-2020 fincs
// Copyright (C) 1999-2008  Brian Paul   All Rights Reserved.

//! What the front end knows about the driver: limits, options and extensions of the OpenGL context
//! that uam sets up.

pub const MAX_TEXTURE_MBYTES: u32 = 0;
pub const MAX_TEXTURE_LEVELS: u32 = 15;
pub const MAX_CUBE_TEXTURE_LEVELS: u32 = 15;
pub const MAX_ARRAY_TEXTURE_LAYERS: u32 = 2048;
pub const MAX_TEXTURE_RECT_SIZE: u32 = 16384;
pub const MAX_TEXTURE_COORD_UNITS: u32 = 0;
pub const MAX_COMBINED_TEXTURE_IMAGE_UNITS: u32 = 32;
pub const MAX_TEXTURE_UNITS: u32 = 0;
pub const MAX_TEXTURE_MAX_ANISOTROPY: f32 = 16.0;
pub const MAX_TEXTURE_LOD_BIAS: f32 = 15.0;
pub const MAX_ARRAY_LOCK_SIZE: u32 = 0;
pub const SUB_PIXEL_BITS: i32 = 8;
pub const MIN_POINT_SIZE: f32 = 1.0;
pub const MAX_POINT_SIZE: f32 = 63.0;
pub const POINT_SIZE_GRANULARITY: f32 = 0.0;
pub const MIN_LINE_WIDTH: f32 = 0.0;
pub const MAX_LINE_WIDTH: f32 = 10.0;
pub const LINE_WIDTH_GRANULARITY: f32 = 0.0;
pub const MAX_CLIP_PLANES: u32 = 8;
pub const MAX_LIGHTS: u32 = 0;
pub const MAX_VIEWPORTS: u32 = 16;
pub const MAX_WINDOW_RECTANGLES: u32 = 8;
pub const MAX_PROGRAM_MATRICES: u32 = 0;
pub const MAX_PROGRAM_MATRIX_STACK_DEPTH: u32 = 0;
pub const MAX_DRAW_BUFFERS: u32 = 8;
pub const MAX_COLOR_ATTACHMENTS: u32 = 8;
pub const MAX_RENDERBUFFER_SIZE: u32 = 16384;
pub const MAX_SAMPLES: u32 = 8;
pub const MAX_VARYING: u32 = 32;
pub const MAX_COMBINED_UNIFORM_BLOCKS: u32 = 16;
pub const MAX_UNIFORM_BUFFER_BINDINGS: u32 = 16;
pub const MAX_UNIFORM_BLOCK_SIZE: u32 = 65536;
pub const MAX_COMBINED_SHADER_STORAGE_BLOCKS: u32 = 16;
pub const MAX_SHADER_STORAGE_BUFFER_BINDINGS: u32 = 16;
pub const MAX_SHADER_STORAGE_BLOCK_SIZE: u32 = 134217728;
pub const MAX_USER_ASSIGNABLE_UNIFORM_LOCATIONS: u32 = 81920;
pub const MAX_GEOMETRY_OUTPUT_VERTICES: u32 = 1024;
pub const MAX_GEOMETRY_TOTAL_OUTPUT_COMPONENTS: u32 = 1024;
pub const MAX_GEOMETRY_SHADER_INVOCATIONS: u32 = 32;
pub const GLSL_VERSION: u32 = 460;
pub const FORCE_GLSL_EXTENSIONS_WARN: bool = false;
pub const FORCE_GLSL_VERSION: u32 = 0;
pub const ALLOW_GLSL_EXTENSION_DIRECTIVE_MID_SHADER: bool = false;
pub const ALLOW_GLSL_BUILTIN_CONSTANT_EXPRESSION: bool = false;
pub const ALLOW_GLSL_RELAXED_ES: bool = false;
pub const ALLOW_GLSL_BUILTIN_VARIABLE_REDECLARATION: bool = false;
pub const ALLOW_GLSL_CROSS_STAGE_INTERPOLATION_MISMATCH: bool = false;
pub const ALLOW_LAYOUT_QUALIFIERS_ON_FUNCTION_PARAMETERS: bool = false;
pub const FORCE_GLSL_ABS_SQRT: bool = false;
pub const GLSL_ZERO_INIT: bool = false;
pub const NATIVE_INTEGERS: bool = true;
pub const VERTEX_ID_IS_ZERO_BASED: bool = false;
pub const UNIFORM_BOOLEAN_TRUE: u32 = u32::MAX;
pub const CONTEXT_FLAGS: u32 = 0;
pub const MAX_TRANSFORM_FEEDBACK_BUFFERS: u32 = 4;
pub const MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS: u32 = 128;
pub const MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS: u32 = 128;
pub const MAX_VERTEX_STREAMS: u32 = 4;
pub const MIN_PROGRAM_TEXEL_OFFSET: i32 = -8;
pub const MAX_PROGRAM_TEXEL_OFFSET: i32 = 7;
pub const MAX_DUAL_SOURCE_DRAW_BUFFERS: u32 = 1;
pub const GLSL_SKIP_STRICT_MAX_UNIFORM_LIMIT_CHECK: bool = false;
pub const GLSL_FRAG_COORD_IS_SYS_VAL: bool = false;
pub const GLSL_FRONT_FACING_IS_SYS_VAL: bool = true;
pub const GLSL_OPTIMIZE_CONSERVATIVELY: bool = false;
pub const GLSL_TESS_LEVELS_AS_INPUTS: bool = false;
pub const DISABLE_VARYING_PACKING: bool = false;
pub const USE_STD430_AS_DEFAULT_PACKING: bool = false;
pub const GENERATE_TEMPORARY_NAMES: bool = false;
pub const DISABLE_GLSL_LINE_CONTINUATIONS: bool = false;
pub const MAX_ATOMIC_BUFFER_BINDINGS: u32 = 0;
pub const MAX_ATOMIC_BUFFER_SIZE: u32 = 0;
pub const MAX_COMBINED_ATOMIC_BUFFERS: u32 = 0;
pub const MAX_COMBINED_ATOMIC_COUNTERS: u32 = 0;
pub const MAX_IMAGE_UNITS: u32 = 8;
pub const MAX_COMBINED_SHADER_OUTPUT_RESOURCES: u32 = 32;
pub const MAX_IMAGE_SAMPLES: u32 = 8;
pub const MAX_COMBINED_IMAGE_UNIFORMS: u32 = 8;
pub const MAX_COMPUTE_WORK_GROUP_COUNT: [u32; 3] = [2147483647, 65535, 65535];
pub const MAX_COMPUTE_WORK_GROUP_SIZE: [u32; 3] = [1024, 1024, 64];
pub const MAX_COMPUTE_WORK_GROUP_INVOCATIONS: u32 = 1024;
pub const MAX_COMPUTE_SHARED_MEMORY_SIZE: u32 = 65536;
pub const MIN_FRAGMENT_INTERPOLATION_OFFSET: f32 = 0.0;
pub const MAX_FRAGMENT_INTERPOLATION_OFFSET: f32 = 0.0;
pub const MAX_PATCH_VERTICES: u32 = 32;
pub const MAX_TESS_GEN_LEVEL: u32 = 0;
pub const MAX_TESS_PATCH_COMPONENTS: u32 = 120;
pub const MAX_TESS_CONTROL_TOTAL_OUTPUT_COMPONENTS: u32 = 0;
pub const LOWER_TESS_LEVEL: bool = true;
pub const LOWER_CS_DERIVED_VARIABLES: bool = true;
pub const NO_PRIMITIVE_BOUNDING_BOX_OUTPUT: bool = true;
pub const PACKED_DRIVER_UNIFORM_STORAGE: bool = false;

/// Limits that are the same for each stage.
pub mod stage {
    pub const MAX_UNIFORM_COMPONENTS: u32 = 16384;
    pub const MAX_OUTPUT_COMPONENTS: u32 = 128;
    pub const MAX_UNIFORM_BLOCKS: u32 = 16;
    pub const MAX_COMBINED_UNIFORM_COMPONENTS: u32 = 278528;
    pub const MAX_TEXTURE_IMAGE_UNITS: u32 = 32;
    pub const MAX_ATOMIC_BUFFERS: u32 = 0;
    pub const MAX_ATOMIC_COUNTERS: u32 = 0;
    pub const MAX_IMAGE_UNIFORMS: u32 = 8;
    pub const MAX_SHADER_STORAGE_BLOCKS: u32 = 16;

    /// By the number of the stage.
    pub const MAX_ATTRIBS: [u32; 6] = [16, 31, 32, 32, 32, 32];
    /// By the number of the stage.
    pub const MAX_INPUT_COMPONENTS: [u32; 6] = [64, 124, 128, 128, 128, 128];
}

/// Options of the optimization passes. All others that the original has are off.
pub mod options {
    pub const LOWER_COMBINED_CLIP_CULL_DISTANCE: bool = true;
    /// By the number of the stage.
    pub const EMIT_NO_INDIRECT_OUTPUT: [bool; 6] = [false, false, false, false, true, false];
    pub const MAX_IF_DEPTH: u32 = 16;
    pub const MAX_UNROLL_ITERATIONS: u32 = 16384;
    pub const LOWER_BUFFER_INTERFACE_BLOCKS: bool = true;
}

/// The extensions that are on and that the compiler asks for.
pub const EXTENSIONS: &[&str] = &[
    "dummy_true",
    "ARB_ES2_compatibility",
    "ARB_ES3_compatibility",
    "ARB_ES3_1_compatibility",
    "ARB_ES3_2_compatibility",
    "ARB_arrays_of_arrays",
    "ARB_bindless_texture",
    "ARB_compute_shader",
    "ARB_compute_variable_group_size",
    "ARB_conservative_depth",
    "ARB_cull_distance",
    "ARB_depth_texture",
    "ARB_draw_elements_base_vertex",
    "ARB_draw_instanced",
    "ARB_fragment_coord_conventions",
    "ARB_fragment_layer_viewport",
    "ARB_fragment_program",
    "ARB_fragment_program_shadow",
    "ARB_fragment_shader",
    "ARB_enhanced_layouts",
    "ARB_explicit_attrib_location",
    "ARB_explicit_uniform_location",
    "ARB_gpu_shader5",
    "ARB_gpu_shader_fp64",
    "ARB_gpu_shader_int64",
    "ARB_half_float_vertex",
    "ARB_internalformat_query",
    "ARB_internalformat_query2",
    "ARB_map_buffer_range",
    "ARB_sample_shading",
    "ARB_shader_atomic_counter_ops",
    "ARB_shader_ballot",
    "ARB_shader_bit_encoding",
    "ARB_shader_draw_parameters",
    "ARB_shader_group_vote",
    "ARB_shader_image_load_store",
    "ARB_shader_image_size",
    "ARB_shader_precision",
    "ARB_shader_stencil_export",
    "ARB_shader_storage_buffer_object",
    "ARB_shader_texture_lod",
    "ARB_shader_viewport_layer_array",
    "ARB_shading_language_packing",
    "ARB_shading_language_420pack",
    "ARB_shadow",
    "ARB_sync",
    "ARB_tessellation_shader",
    "ARB_texture_border_clamp",
    "ARB_texture_cube_map",
    "ARB_texture_cube_map_array",
    "ARB_texture_env_combine",
    "ARB_texture_env_crossbar",
    "ARB_texture_env_dot3",
    "ARB_texture_gather",
    "ARB_texture_multisample",
    "ARB_texture_query_levels",
    "ARB_texture_query_lod",
    "ARB_uniform_buffer_object",
    "ARB_vertex_attrib_64bit",
    "ARB_vertex_program",
    "ARB_vertex_shader",
    "ARB_viewport_array",
    "EXT_blend_color",
    "EXT_blend_func_separate",
    "EXT_blend_minmax",
    "EXT_gpu_program_parameters",
    "EXT_pixel_buffer_object",
    "EXT_point_parameters",
    "EXT_provoking_vertex",
    "EXT_shader_integer_mix",
    "EXT_stencil_two_side",
    "EXT_texture_array",
    "EXT_texture_env_dot3",
    "OES_primitive_bounding_box",
    "OES_sample_variables",
    "OES_standard_derivatives",
    "OES_texture_cube_map_array",
    "OES_viewport_array",
    "AMD_vertex_shader_layer",
    "ATI_texture_env_combine3",
    "ATI_fragment_shader",
    "MESA_pack_invert",
    "MESA_shader_integer_functions",
    "NV_fog_distance",
    "NV_texture_env_combine4",
    "NV_texture_rectangle",
    "NV_viewport_array2",
    "OES_EGL_image",
    "OES_draw_texture",
    "OES_depth_texture_cube_map",
    "OES_EGL_image_external",
    "OES_geometry_shader",
];

/// Whether the context has an extension, by its name without `GL_`.
pub fn has_extension(name: &str) -> bool {
    EXTENSIONS.contains(&name)
}
