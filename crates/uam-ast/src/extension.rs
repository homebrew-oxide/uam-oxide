// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

use uam_types::named_enum;

named_enum! {
    /// The extensions that a shader can turn on, without `GL_`.
    #[allow(non_camel_case_types)]
    pub enum Extension {
        ARB_ES3_1_compatibility = "ARB_ES3_1_compatibility",
        ARB_ES3_2_compatibility = "ARB_ES3_2_compatibility",
        ARB_arrays_of_arrays = "ARB_arrays_of_arrays",
        ARB_bindless_texture = "ARB_bindless_texture",
        ARB_compatibility = "ARB_compatibility",
        ARB_compute_shader = "ARB_compute_shader",
        ARB_compute_variable_group_size = "ARB_compute_variable_group_size",
        ARB_conservative_depth = "ARB_conservative_depth",
        ARB_cull_distance = "ARB_cull_distance",
        ARB_derivative_control = "ARB_derivative_control",
        ARB_draw_buffers = "ARB_draw_buffers",
        ARB_draw_instanced = "ARB_draw_instanced",
        ARB_enhanced_layouts = "ARB_enhanced_layouts",
        ARB_explicit_attrib_location = "ARB_explicit_attrib_location",
        ARB_explicit_uniform_location = "ARB_explicit_uniform_location",
        ARB_fragment_coord_conventions = "ARB_fragment_coord_conventions",
        ARB_fragment_layer_viewport = "ARB_fragment_layer_viewport",
        ARB_fragment_shader_interlock = "ARB_fragment_shader_interlock",
        ARB_gpu_shader5 = "ARB_gpu_shader5",
        ARB_gpu_shader_fp64 = "ARB_gpu_shader_fp64",
        ARB_gpu_shader_int64 = "ARB_gpu_shader_int64",
        ARB_post_depth_coverage = "ARB_post_depth_coverage",
        ARB_sample_shading = "ARB_sample_shading",
        ARB_separate_shader_objects = "ARB_separate_shader_objects",
        ARB_shader_atomic_counter_ops = "ARB_shader_atomic_counter_ops",
        ARB_shader_atomic_counters = "ARB_shader_atomic_counters",
        ARB_shader_ballot = "ARB_shader_ballot",
        ARB_shader_bit_encoding = "ARB_shader_bit_encoding",
        ARB_shader_clock = "ARB_shader_clock",
        ARB_shader_draw_parameters = "ARB_shader_draw_parameters",
        ARB_shader_group_vote = "ARB_shader_group_vote",
        ARB_shader_image_load_store = "ARB_shader_image_load_store",
        ARB_shader_image_size = "ARB_shader_image_size",
        ARB_shader_precision = "ARB_shader_precision",
        ARB_shader_stencil_export = "ARB_shader_stencil_export",
        ARB_shader_storage_buffer_object = "ARB_shader_storage_buffer_object",
        ARB_shader_subroutine = "ARB_shader_subroutine",
        ARB_shader_texture_image_samples = "ARB_shader_texture_image_samples",
        ARB_shader_texture_lod = "ARB_shader_texture_lod",
        ARB_shader_viewport_layer_array = "ARB_shader_viewport_layer_array",
        ARB_shading_language_420pack = "ARB_shading_language_420pack",
        ARB_shading_language_packing = "ARB_shading_language_packing",
        ARB_tessellation_shader = "ARB_tessellation_shader",
        ARB_texture_cube_map_array = "ARB_texture_cube_map_array",
        ARB_texture_gather = "ARB_texture_gather",
        ARB_texture_multisample = "ARB_texture_multisample",
        ARB_texture_query_levels = "ARB_texture_query_levels",
        ARB_texture_query_lod = "ARB_texture_query_lod",
        ARB_texture_rectangle = "ARB_texture_rectangle",
        ARB_uniform_buffer_object = "ARB_uniform_buffer_object",
        ARB_vertex_attrib_64bit = "ARB_vertex_attrib_64bit",
        ARB_viewport_array = "ARB_viewport_array",
        KHR_blend_equation_advanced = "KHR_blend_equation_advanced",
        OES_EGL_image_external = "OES_EGL_image_external",
        OES_EGL_image_external_essl3 = "OES_EGL_image_external_essl3",
        OES_geometry_point_size = "OES_geometry_point_size",
        OES_geometry_shader = "OES_geometry_shader",
        OES_gpu_shader5 = "OES_gpu_shader5",
        OES_primitive_bounding_box = "OES_primitive_bounding_box",
        OES_sample_variables = "OES_sample_variables",
        OES_shader_image_atomic = "OES_shader_image_atomic",
        OES_shader_io_blocks = "OES_shader_io_blocks",
        OES_shader_multisample_interpolation = "OES_shader_multisample_interpolation",
        OES_standard_derivatives = "OES_standard_derivatives",
        OES_tessellation_point_size = "OES_tessellation_point_size",
        OES_tessellation_shader = "OES_tessellation_shader",
        OES_texture_3D = "OES_texture_3D",
        OES_texture_buffer = "OES_texture_buffer",
        OES_texture_cube_map_array = "OES_texture_cube_map_array",
        OES_texture_storage_multisample_2d_array = "OES_texture_storage_multisample_2d_array",
        OES_viewport_array = "OES_viewport_array",
        AMD_conservative_depth = "AMD_conservative_depth",
        AMD_gpu_shader_int64 = "AMD_gpu_shader_int64",
        AMD_shader_stencil_export = "AMD_shader_stencil_export",
        AMD_shader_trinary_minmax = "AMD_shader_trinary_minmax",
        AMD_texture_texture4 = "AMD_texture_texture4",
        AMD_vertex_shader_layer = "AMD_vertex_shader_layer",
        AMD_vertex_shader_viewport_index = "AMD_vertex_shader_viewport_index",
        ANDROID_extension_pack_es31a = "ANDROID_extension_pack_es31a",
        EXT_blend_func_extended = "EXT_blend_func_extended",
        EXT_clip_cull_distance = "EXT_clip_cull_distance",
        EXT_draw_buffers = "EXT_draw_buffers",
        EXT_frag_depth = "EXT_frag_depth",
        EXT_geometry_point_size = "EXT_geometry_point_size",
        EXT_geometry_shader = "EXT_geometry_shader",
        EXT_gpu_shader5 = "EXT_gpu_shader5",
        EXT_primitive_bounding_box = "EXT_primitive_bounding_box",
        EXT_separate_shader_objects = "EXT_separate_shader_objects",
        EXT_shader_framebuffer_fetch = "EXT_shader_framebuffer_fetch",
        EXT_shader_framebuffer_fetch_non_coherent = "EXT_shader_framebuffer_fetch_non_coherent",
        EXT_shader_implicit_conversions = "EXT_shader_implicit_conversions",
        EXT_shader_integer_mix = "EXT_shader_integer_mix",
        EXT_shader_io_blocks = "EXT_shader_io_blocks",
        EXT_shader_samples_identical = "EXT_shader_samples_identical",
        EXT_tessellation_point_size = "EXT_tessellation_point_size",
        EXT_tessellation_shader = "EXT_tessellation_shader",
        EXT_texture_array = "EXT_texture_array",
        EXT_texture_buffer = "EXT_texture_buffer",
        EXT_texture_cube_map_array = "EXT_texture_cube_map_array",
        INTEL_conservative_rasterization = "INTEL_conservative_rasterization",
        INTEL_shader_atomic_float_minmax = "INTEL_shader_atomic_float_minmax",
        MESA_shader_integer_functions = "MESA_shader_integer_functions",
        NV_fragment_shader_interlock = "NV_fragment_shader_interlock",
        NV_image_formats = "NV_image_formats",
        NV_shader_atomic_float = "NV_shader_atomic_float",
        NV_viewport_array2 = "NV_viewport_array2",
    }
}

/// Which extensions are on in a shader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extensions {
    enabled: u128,
    warned: u128,
}

impl Extensions {
    pub fn has(self, extension: Extension) -> bool {
        self.enabled >> extension as u32 & 1 != 0
    }

    /// Whether a use of the extension gives a warning.
    pub fn warns(self, extension: Extension) -> bool {
        self.warned >> extension as u32 & 1 != 0
    }

    pub fn set(&mut self, extension: Extension, enable: bool, warn: bool) {
        let bit = 1 << extension as u32;
        self.enabled = self.enabled & !bit | if enable { bit } else { 0 };
        self.warned = self.warned & !bit | if warn { bit } else { 0 };
    }
}
