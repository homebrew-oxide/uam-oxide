// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

//! What `#version` and `#extension` do.

use uam_ast::{Extension, Loc, State};
use uam_types::context;

/// A version of the language and the OpenGL that comes with it.
struct Version {
    number: u32,
    is_es: bool,
    gl_version: u32,
}

const fn desktop(number: u32, gl_version: u32) -> Version {
    Version {
        number,
        is_es: false,
        gl_version,
    }
}

const fn es(number: u32, gl_version: u32) -> Version {
    Version {
        number,
        is_es: true,
        gl_version,
    }
}

#[doc(alias = "known_desktop_glsl_versions")]
const VERSIONS: &[Version] = &[
    desktop(110, 20),
    desktop(120, 21),
    desktop(130, 30),
    desktop(140, 31),
    desktop(150, 32),
    desktop(330, 33),
    desktop(400, 40),
    desktop(410, 41),
    desktop(420, 42),
    desktop(430, 43),
    desktop(440, 44),
    desktop(450, 45),
    desktop(460, 46),
    es(100, 20),
    es(300, 30),
    es(310, 31),
    es(320, 32),
];

fn find_version(number: u32, is_es: bool) -> Option<&'static Version> {
    let mut versions = VERSIONS.iter();
    versions.find(|version| version.number == number && version.is_es == is_es)
}

#[doc(alias = "supported_version_string")]
fn supported_versions() -> String {
    let mut out = String::new();
    for (index, version) in VERSIONS.iter().enumerate() {
        out += match index {
            0 => "",
            _ if index == VERSIONS.len() - 1 => ", and ",
            _ => ", ",
        };
        out += &format!("{}.{:02}", version.number / 100, version.number % 100);
        if version.is_es {
            out += " ES";
        }
    }
    out
}

/// Changes the version of the shader. `profile` is the word behind the number.
#[doc(alias = "process_version_directive")]
pub fn version(state: &mut State, loc: Loc, number: i32, profile: Option<&str>) {
    let mut is_es = false;
    let mut is_compat = false;
    match profile {
        None | Some("") => {}
        Some("es") => is_es = true,
        Some("core") if number >= 150 => {}
        Some("compatibility") if number >= 150 => {
            is_compat = true;
            state.error(loc, "the compatibility profile is not supported");
        }
        Some(profile) if number >= 150 => state.error(
            loc,
            format_args!(
                "\"{profile}\" is not a valid shading language profile; \
                 if present, it must be \"core\""
            ),
        ),
        Some(_) => state.error(loc, "illegal text following version number"),
    }

    if number == 100 {
        if is_es {
            let message = "GLSL 1.00 ES should be selected using `#version 100'";
            state.error(loc, message);
        }
        is_es = true;
    }
    if is_es {
        let warn = state.extensions.warns(Extension::ARB_texture_rectangle);
        state
            .extensions
            .set(Extension::ARB_texture_rectangle, false, warn);
    }
    state.es_shader = is_es;
    state.language_version = number as u32;
    state.compat_shader = is_compat || (!is_es && state.language_version < 140);

    if let Some(version) = find_version(state.language_version, is_es) {
        state.gl_version = version.gl_version;
        return;
    }
    let message = format!(
        "{} is not supported. Supported versions are: {}",
        state.version(),
        supported_versions()
    );
    state.error(loc, message);
    // What follows needs a version that exists.
    state.language_version = context::GLSL_VERSION;
}

/// The name in the context of the driver that turns an extension on, if it is not the same.
fn capability(extension: Extension) -> &'static str {
    use Extension::*;
    match extension {
        ARB_draw_buffers
        | ARB_separate_shader_objects
        | ARB_shader_subroutine
        | OES_shader_io_blocks
        | OES_texture_3D
        | AMD_shader_trinary_minmax
        | EXT_frag_depth
        | EXT_draw_buffers
        | EXT_separate_shader_objects
        | EXT_shader_implicit_conversions
        | EXT_shader_io_blocks => "dummy_true",
        ARB_texture_rectangle => "NV_texture_rectangle",
        OES_EGL_image_external_essl3 => "OES_EGL_image_external",
        OES_geometry_point_size | EXT_geometry_point_size | EXT_geometry_shader => {
            "OES_geometry_shader"
        }
        OES_gpu_shader5 | EXT_gpu_shader5 => "ARB_gpu_shader5",
        OES_shader_image_atomic | NV_image_formats => "ARB_shader_image_load_store",
        OES_shader_multisample_interpolation => "OES_sample_variables",
        OES_tessellation_point_size
        | OES_tessellation_shader
        | EXT_tessellation_point_size
        | EXT_tessellation_shader => "ARB_tessellation_shader",
        OES_texture_storage_multisample_2d_array => "ARB_texture_multisample",
        AMD_conservative_depth => "ARB_conservative_depth",
        AMD_gpu_shader_int64 => "ARB_gpu_shader_int64",
        AMD_shader_stencil_export => "ARB_shader_stencil_export",
        AMD_texture_texture4 => "ARB_texture_gather",
        EXT_blend_func_extended => "ARB_blend_func_extended",
        EXT_clip_cull_distance => "ARB_cull_distance",
        EXT_primitive_bounding_box => "OES_primitive_bounding_box",
        EXT_texture_buffer => "OES_texture_buffer",
        EXT_texture_cube_map_array => "OES_texture_cube_map_array",
        NV_fragment_shader_interlock => "ARB_fragment_shader_interlock",
        _ => extension.name(),
    }
}

/// The extensions that a shader can turn on.
#[doc(alias = "_mesa_glsl_supported_extensions")]
fn supported_extensions() -> impl Iterator<Item = Extension> {
    let all = Extension::ALL.iter().copied();
    all.filter(|extension| context::has_extension(capability(*extension)))
}

/// The macros that tell a shader which extensions there are.
#[doc(alias = "add_builtin_defines")]
pub fn extension_macros(version: u32, is_es: bool) -> impl Iterator<Item = String> {
    let is_known = find_version(version, is_es).is_some();
    let extensions = supported_extensions().filter(move |_| is_known);
    extensions.map(|extension| format!("GL_{}", extension.name()))
}

/// Turns extensions on or off. Returns whether the parser can go on.
#[doc(alias = "_mesa_glsl_process_extension")]
pub fn extension(
    state: &mut State,
    (name, name_loc): (&str, Loc),
    (behavior, behavior_loc): (&str, Loc),
) -> bool {
    let (enable, warn) = match behavior {
        "warn" => (true, true),
        "require" | "enable" => (true, false),
        "disable" => (false, false),
        _ => {
            let message = format_args!("unknown extension behavior `{behavior}'");
            state.error(behavior_loc, message);
            return false;
        }
    };

    if name == "all" {
        if enable && !warn {
            state.error(name_loc, format_args!("cannot {behavior} all extensions"));
            return false;
        }
        for extension in supported_extensions() {
            state.extensions.set(extension, enable, warn);
        }
        return true;
    }

    let known = name.strip_prefix("GL_").and_then(Extension::from_name);
    if let Some(extension) = known.filter(|known| supported_extensions().any(|e| e == *known)) {
        state.extensions.set(extension, enable, warn);
        return true;
    }
    let stage = state.stage.name();
    let message = format!("extension `{name}' unsupported in {stage} shader");
    if behavior == "require" {
        state.error(name_loc, message);
        return false;
    }
    state.warning(name_loc, message);
    true
}
