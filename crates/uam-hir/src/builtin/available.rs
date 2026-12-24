// SPDX-License-Identifier: MIT
// Copyright © 2013 Intel Corporation

//! Which shaders have a built-in function.

use uam_ast::Extension::*;
use uam_ast::State;
use uam_types::Stage;

/// Whether a shader with this version, stage and these extensions has the function.
#[doc(alias = "builtin_available_predicate")]
pub type Available = fn(&State) -> bool;

macro_rules! available {
    ($($name:ident($s:ident) $test:expr;)*) => {
        $(pub fn $name($s: &State) -> bool {
            $test
        })*
    };
}

available! {
    compatibility_vs_only(s) s.stage == Stage::Vertex && (s.compat_shader || s.has(ARB_compatibility)) && !s.es_shader;
    fs_only(s) s.stage == Stage::Fragment;
    gs_only(s) s.stage == Stage::Geometry;
    v110(s) !s.es_shader;
    v110_fs_only(s) !s.es_shader && s.stage == Stage::Fragment;
    v120(s) s.is_version(120, 300);
    v130(s) s.is_version(130, 300);
    v130_desktop(s) s.is_version(130, 0);
    v460_desktop(s) s.is_version(460, 0);
    v130_fs_only(s) s.is_version(130, 300) && s.stage == Stage::Fragment;
    v140_or_es3(s) s.is_version(140, 300);
    v400_fs_only(s) s.is_version(400, 0) && s.stage == Stage::Fragment;
    texture_rectangle(s) s.has(ARB_texture_rectangle);
    texture_external(s) s.has(OES_EGL_image_external);
    texture_external_es3(s) s.has(OES_EGL_image_external_essl3) && s.es_shader && s.is_version(0, 300);
    lod_exists_in_stage(s) s.stage == Stage::Vertex || s.is_version(130, 300) || s.has(ARB_shader_texture_lod);
    v110_lod(s) !s.es_shader && lod_exists_in_stage(s);
    texture_buffer(s) s.is_version(140, 320) || s.has(EXT_texture_buffer) || s.has(OES_texture_buffer);
    shader_texture_lod(s) s.has(ARB_shader_texture_lod);
    shader_texture_lod_and_rect(s) s.has(ARB_shader_texture_lod) && s.has(ARB_texture_rectangle);
    shader_bit_encoding(s) s.is_version(330, 300) || s.has(ARB_shader_bit_encoding) || s.has(ARB_gpu_shader5);
    shader_integer_mix(s) s.is_version(450, 310) || s.has(ARB_ES3_1_compatibility) || (v130(s) && s.has(EXT_shader_integer_mix));
    shader_packing_or_es3(s) s.has(ARB_shading_language_packing) || s.is_version(420, 300);
    shader_packing_or_es3_or_gpu_shader5(s) s.has(ARB_shading_language_packing) || s.has(ARB_gpu_shader5) || s.is_version(400, 300);
    gpu_shader5(s) s.is_version(400, 0) || s.has(ARB_gpu_shader5);
    gpu_shader5_es(s) s.is_version(400, 320) || s.has(ARB_gpu_shader5) || s.has(EXT_gpu_shader5) || s.has(OES_gpu_shader5);
    gpu_shader5_or_cube_map_array(s) s.is_version(400, 320) || s.has(ARB_gpu_shader5) || s.has(EXT_texture_cube_map_array) || s.has(OES_texture_cube_map_array);
    es31_not_gs5(s) s.is_version(0, 310) && !gpu_shader5_es(s);
    gpu_shader5_or_es31(s) s.is_version(400, 310) || s.has(ARB_gpu_shader5);
    shader_packing_or_es31_or_gpu_shader5(s) s.has(ARB_shading_language_packing) || s.has(ARB_gpu_shader5) || s.is_version(400, 310);
    gpu_shader5_or_es31_or_integer_functions(s) gpu_shader5_or_es31(s) || s.has(MESA_shader_integer_functions);
    fs_interpolate_at(s) s.stage == Stage::Fragment && (s.is_version(400, 320) || s.has(ARB_gpu_shader5) || s.has(OES_shader_multisample_interpolation));
    texture_array_lod(s) lod_exists_in_stage(s) && s.has(EXT_texture_array);
    fs_texture_array(s) s.stage == Stage::Fragment && s.has(EXT_texture_array);
    texture_array(s) s.has(EXT_texture_array);
    texture_multisample(s) s.is_version(150, 310) || s.has(ARB_texture_multisample);
    texture_multisample_array(s) s.is_version(150, 320) || s.has(ARB_texture_multisample) || s.has(OES_texture_storage_multisample_2d_array);
    fs_texture_cube_map_array(s) s.stage == Stage::Fragment && s.has_texture_cube_map_array();
    texture_cube_map_array(s) s.has_texture_cube_map_array();
    texture_query_levels(s) s.is_version(430, 0) || s.has(ARB_texture_query_levels);
    texture_query_lod(s) s.stage == Stage::Fragment && s.has(ARB_texture_query_lod);
    texture_gather_cube_map_array(s) s.is_version(400, 320) || s.has(ARB_texture_gather) || s.has(ARB_gpu_shader5) || s.has(EXT_texture_cube_map_array) || s.has(OES_texture_cube_map_array);
    texture_texture4(s) s.has(AMD_texture_texture4);
    texture_gather_or_es31(s) s.is_version(400, 310) || s.has(ARB_texture_gather) || s.has(ARB_gpu_shader5);
    texture_gather_only_or_es31(s) !s.is_version(400, 320) && !s.has(ARB_gpu_shader5) && !s.has(EXT_gpu_shader5) && !s.has(OES_gpu_shader5) && (s.has(ARB_texture_gather) || s.is_version(0, 310));
    fs_oes_derivatives(s) s.stage == Stage::Fragment && (s.is_version(110, 300) || s.has(OES_standard_derivatives));
    fs_derivative_control(s) s.stage == Stage::Fragment && (s.is_version(450, 0) || s.has(ARB_derivative_control));
    tex3d(s) !s.es_shader || s.has(OES_texture_3D) || s.language_version >= 300;
    fs_tex3d(s) s.stage == Stage::Fragment && (!s.es_shader || s.has(OES_texture_3D));
    tex3d_lod(s) tex3d(s) && lod_exists_in_stage(s);
    shader_atomic_counters(s) s.has_atomic_counters();
    shader_atomic_counter_ops(s) s.has(ARB_shader_atomic_counter_ops);
    shader_atomic_counter_ops_or_v460_desktop(s) s.has(ARB_shader_atomic_counter_ops) || v460_desktop(s);
    shader_ballot(s) s.has(ARB_shader_ballot);
    shader_storage_buffer_object(s) s.has_shader_storage_buffer_objects();
    shader_trinary_minmax(s) s.has(AMD_shader_trinary_minmax);
    shader_image_load_store(s) s.is_version(420, 310) || s.has(ARB_shader_image_load_store);
    shader_image_atomic(s) s.is_version(420, 320) || s.has(ARB_shader_image_load_store) || s.has(OES_shader_image_atomic);
    shader_image_atomic_exchange_float(s) s.is_version(450, 320) || s.has(ARB_ES3_1_compatibility) || s.has(OES_shader_image_atomic) || s.has(NV_shader_atomic_float);
    shader_image_size(s) s.is_version(430, 310) || s.has(ARB_shader_image_size);
    shader_samples(s) s.is_version(450, 0) || s.has(ARB_shader_texture_image_samples);
    gs_streams(s) gpu_shader5(s) && gs_only(s);
    fp64(s) s.has_double();
    int64(s) s.has_int64();
    int64_fp64(s) s.has_int64() && s.has_double();
    compute_shader(s) s.stage == Stage::Compute;
    compute_shader_supported(s) s.has_compute_shader();
    buffer_atomics_supported(s) compute_shader(s) || shader_storage_buffer_object(s);
    barrier_supported(s) compute_shader(s) || s.stage == Stage::TessCtrl;
    vote(s) s.has(ARB_shader_group_vote);
    vote_or_v460_desktop(s) s.has(ARB_shader_group_vote) || v460_desktop(s);
}

pub fn always(_: &State) -> bool {
    true
}
