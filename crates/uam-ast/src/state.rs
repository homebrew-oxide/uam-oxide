// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

use std::fmt::{Display, Write as _};

use uam_types::{ConversionRules, Stage};

use crate::{Extension, Extensions, Flags, Loc, Node, Qualifier};

/// A shader behind the parser: the syntax tree with everything that is known about it.
#[doc(alias = "_mesa_glsl_parse_state")]
#[derive(Debug)]
pub struct State {
    pub stage: Stage,
    pub translation_unit: Vec<Node>,
    /// There was an error, so the shader does not compile.
    pub error: bool,
    pub info_log: String,
    pub warnings_enabled: bool,

    pub language_version: u32,
    pub es_shader: bool,
    pub compat_shader: bool,
    pub gl_version: u32,
    pub extensions: Extensions,

    pub default_uniform_qualifier: Qualifier,
    pub default_shader_storage_qualifier: Qualifier,
    pub in_qualifier: Qualifier,
    pub out_qualifier: Qualifier,

    pub all_invariant: bool,
    pub fs_redeclares_gl_fragcoord: bool,
    pub fs_origin_upper_left: bool,
    pub fs_pixel_center_integer: bool,
    pub fs_redeclares_gl_fragcoord_with_no_layout_qualifiers: bool,
    pub fs_uses_gl_fragcoord: bool,
    pub fs_early_fragment_tests: bool,
    pub fs_inner_coverage: bool,
    pub fs_post_depth_coverage: bool,
    pub fs_pixel_interlock_ordered: bool,
    pub fs_pixel_interlock_unordered: bool,
    pub fs_sample_interlock_ordered: bool,
    pub fs_sample_interlock_unordered: bool,
    pub fs_blend_support: u32,
    pub gs_input_prim_type_specified: bool,
    pub gs_input_size: u32,
    pub tcs_output_vertices_specified: bool,
    pub tcs_output_size: u32,
    pub cs_input_local_size_specified: bool,
    pub cs_input_local_size: [u32; 3],
    pub cs_input_local_size_variable_specified: bool,
    pub bindless_sampler_specified: bool,
    pub bindless_image_specified: bool,
    pub bound_sampler_specified: bool,
    pub bound_image_specified: bool,
    pub redeclares_gl_layer: bool,
    pub layer_viewport_relative: bool,
    pub clip_dist_size: u32,
    pub cull_dist_size: u32,
}

/// The name of a language version in messages.
#[doc(alias = "glsl_compute_version_string")]
pub fn version_string(is_es: bool, version: u32) -> String {
    let es = if is_es { " ES" } else { "" };
    format!("GLSL{es} {}.{:02}", version / 100, version % 100)
}

impl State {
    /// The state in front of the first line: version 1.10 without extensions.
    pub fn new(stage: Stage) -> Self {
        let default_block = Qualifier {
            flags: Flags::SHARED | Flags::COLUMN_MAJOR,
            ..Qualifier::default()
        };
        let mut extensions = Extensions::default();
        extensions.set(Extension::ARB_texture_rectangle, true, false);
        Self {
            stage,
            translation_unit: Vec::new(),
            error: false,
            info_log: String::new(),
            warnings_enabled: true,
            language_version: 110,
            es_shader: false,
            compat_shader: true,
            gl_version: 20,
            extensions,
            default_uniform_qualifier: default_block.clone(),
            default_shader_storage_qualifier: default_block,
            in_qualifier: Qualifier::default(),
            out_qualifier: Qualifier::default(),
            all_invariant: false,
            fs_redeclares_gl_fragcoord: false,
            fs_origin_upper_left: false,
            fs_pixel_center_integer: false,
            fs_redeclares_gl_fragcoord_with_no_layout_qualifiers: false,
            fs_uses_gl_fragcoord: false,
            fs_early_fragment_tests: false,
            fs_inner_coverage: false,
            fs_post_depth_coverage: false,
            fs_pixel_interlock_ordered: false,
            fs_pixel_interlock_unordered: false,
            fs_sample_interlock_ordered: false,
            fs_sample_interlock_unordered: false,
            fs_blend_support: 0,
            gs_input_prim_type_specified: false,
            gs_input_size: 0,
            tcs_output_vertices_specified: false,
            tcs_output_size: 0,
            cs_input_local_size_specified: false,
            cs_input_local_size: [0; 3],
            cs_input_local_size_variable_specified: false,
            bindless_sampler_specified: false,
            bindless_image_specified: false,
            bound_sampler_specified: false,
            bound_image_specified: false,
            redeclares_gl_layer: false,
            layer_viewport_relative: false,
            clip_dist_size: 0,
            cull_dist_size: 0,
        }
    }

    fn message(&mut self, loc: Loc, kind: &str, message: impl Display) {
        // Writing to a string does not fail.
        let _ = writeln!(
            self.info_log,
            "{}:{}({}): {kind}: {message}",
            loc.source, loc.first_line, loc.first_column
        );
    }

    /// Adds an error to the messages. The shader does not compile any more.
    #[doc(alias = "_mesa_glsl_error")]
    pub fn error(&mut self, loc: Loc, message: impl Display) {
        self.error = true;
        self.message(loc, "error", message);
    }

    #[doc(alias = "_mesa_glsl_warning")]
    pub fn warning(&mut self, loc: Loc, message: impl Display) {
        if self.warnings_enabled {
            self.message(loc, "warning", message);
        }
    }

    #[doc(alias = "get_version_string")]
    pub fn version(&self) -> String {
        version_string(self.es_shader, self.language_version)
    }

    /// Whether the version is at least the one given for its kind of OpenGL. 0 stands for a kind
    /// that does not have the feature in any version.
    pub fn is_version(&self, desktop: u32, es: u32) -> bool {
        let required = if self.es_shader { es } else { desktop };
        required != 0 && self.language_version >= required
    }

    pub fn has(&self, extension: Extension) -> bool {
        self.extensions.has(extension)
    }

    /// Like [`State::is_version`], and adds an error with `problem` if the version is too low.
    pub fn check_version(
        &mut self,
        desktop: u32,
        es: u32,
        loc: Loc,
        problem: impl Display,
    ) -> bool {
        if self.is_version(desktop, es) {
            return true;
        }
        let required = match (desktop, es) {
            (0, 0) => String::new(),
            (_, 0) => format!(" ({} required)", version_string(false, desktop)),
            (0, _) => format!(" ({} required)", version_string(true, es)),
            _ => format!(
                " ({} or {} required)",
                version_string(false, desktop),
                version_string(true, es)
            ),
        };
        let version = self.version();
        self.error(loc, format_args!("{problem} in {version}{required}"));
        false
    }

    /// Adds an error if `allowed` is not true. `desktop` and `es` say what is missing.
    fn require(
        &mut self,
        allowed: bool,
        loc: Loc,
        message: impl FnOnce(&str) -> String,
        desktop: &str,
        es: &str,
    ) -> bool {
        if !allowed {
            let text = message(if self.es_shader { es } else { desktop });
            self.error(loc, text);
        }
        allowed
    }

    pub fn check_arrays_of_arrays_allowed(&mut self, loc: Loc) -> bool {
        self.require(
            self.has(Extension::ARB_arrays_of_arrays) || self.is_version(430, 310),
            loc,
            |r| format!("{r} required for defining arrays of arrays."),
            "GL_ARB_arrays_of_arrays or GLSL 4.30",
            "GLSL ES 3.10",
        )
    }

    pub fn check_precision_qualifiers_allowed(&mut self, loc: Loc) -> bool {
        self.check_version(130, 100, loc, "precision qualifiers are forbidden")
    }

    pub fn check_bitwise_operations_allowed(&mut self, loc: Loc) -> bool {
        self.check_version(130, 300, loc, "bit-wise operations are forbidden")
    }

    pub fn check_explicit_attrib_stream_allowed(&mut self, loc: Loc) -> bool {
        let required = "GL_ARB_gpu_shader5 extension or GLSL 4.00";
        self.require(
            self.has_explicit_attrib_stream(),
            loc,
            |r| format!("explicit stream requires {r}"),
            required,
            required,
        )
    }

    /// `mode` is the name of the kind of variable.
    pub fn check_explicit_attrib_location_allowed(&mut self, loc: Loc, mode: &str) -> bool {
        self.require(
            self.has_explicit_attrib_location(),
            loc,
            |r| format!("{mode} explicit location requires {r}"),
            "GL_ARB_explicit_attrib_location extension or GLSL 3.30",
            "GLSL ES 3.00",
        )
    }

    /// `mode` is the name of the kind of variable.
    pub fn check_separate_shader_objects_allowed(&mut self, loc: Loc, mode: &str) -> bool {
        self.require(
            self.has_separate_shader_objects(),
            loc,
            |r| format!("{mode} explicit location requires {r}"),
            "GL_ARB_separate_shader_objects extension or GLSL 4.20",
            "GL_EXT_separate_shader_objects extension or GLSL ES 3.10",
        )
    }

    pub fn check_explicit_uniform_location_allowed(&mut self, loc: Loc) -> bool {
        self.require(
            self.has_explicit_attrib_location() && self.has_explicit_uniform_location(),
            loc,
            |r| format!("uniform explicit location requires {r}"),
            "GL_ARB_explicit_uniform_location and either GL_ARB_explicit_attrib_location or GLSL 3.30.",
            "GLSL ES 3.10",
        )
    }

    pub fn has_atomic_counters(&self) -> bool {
        self.has(Extension::ARB_shader_atomic_counters) || self.is_version(420, 310)
    }

    pub fn has_enhanced_layouts(&self) -> bool {
        self.has(Extension::ARB_enhanced_layouts) || self.is_version(440, 0)
    }

    pub fn has_explicit_attrib_stream(&self) -> bool {
        self.has(Extension::ARB_gpu_shader5) || self.is_version(400, 0)
    }

    pub fn has_explicit_attrib_location(&self) -> bool {
        self.has(Extension::ARB_explicit_attrib_location) || self.is_version(330, 300)
    }

    pub fn has_explicit_uniform_location(&self) -> bool {
        self.has(Extension::ARB_explicit_uniform_location) || self.is_version(430, 310)
    }

    pub fn has_uniform_buffer_objects(&self) -> bool {
        self.has(Extension::ARB_uniform_buffer_object) || self.is_version(140, 300)
    }

    pub fn has_shader_storage_buffer_objects(&self) -> bool {
        self.has(Extension::ARB_shader_storage_buffer_object) || self.is_version(430, 310)
    }

    pub fn has_separate_shader_objects(&self) -> bool {
        self.has(Extension::ARB_separate_shader_objects)
            || self.is_version(410, 310)
            || self.has(Extension::EXT_separate_shader_objects)
    }

    pub fn has_double(&self) -> bool {
        self.has(Extension::ARB_gpu_shader_fp64) || self.is_version(400, 0)
    }

    pub fn has_int64(&self) -> bool {
        self.has(Extension::ARB_gpu_shader_int64) || self.has(Extension::AMD_gpu_shader_int64)
    }

    pub fn has_420pack(&self) -> bool {
        self.has(Extension::ARB_shading_language_420pack) || self.is_version(420, 0)
    }

    pub fn has_420pack_or_es31(&self) -> bool {
        self.has(Extension::ARB_shading_language_420pack) || self.is_version(420, 310)
    }

    pub fn has_compute_shader(&self) -> bool {
        self.has(Extension::ARB_compute_shader) || self.is_version(430, 310)
    }

    pub fn has_shader_io_blocks(&self) -> bool {
        self.has(Extension::OES_shader_io_blocks)
            || self.has(Extension::EXT_shader_io_blocks)
            || self.has(Extension::OES_geometry_shader)
            || self.has(Extension::EXT_geometry_shader)
            || self.has(Extension::OES_tessellation_shader)
            || self.has(Extension::EXT_tessellation_shader)
            || self.is_version(150, 320)
    }

    pub fn has_geometry_shader(&self) -> bool {
        self.has(Extension::OES_geometry_shader)
            || self.has(Extension::EXT_geometry_shader)
            || self.is_version(150, 320)
    }

    pub fn has_tessellation_shader(&self) -> bool {
        self.has(Extension::ARB_tessellation_shader)
            || self.has(Extension::OES_tessellation_shader)
            || self.has(Extension::EXT_tessellation_shader)
            || self.is_version(400, 320)
    }

    pub fn has_clip_distance(&self) -> bool {
        self.has(Extension::EXT_clip_cull_distance) || self.is_version(130, 0)
    }

    pub fn has_cull_distance(&self) -> bool {
        self.has(Extension::EXT_clip_cull_distance)
            || self.has(Extension::ARB_cull_distance)
            || self.is_version(450, 0)
    }

    pub fn has_framebuffer_fetch(&self) -> bool {
        self.has(Extension::EXT_shader_framebuffer_fetch)
            || self.has(Extension::EXT_shader_framebuffer_fetch_non_coherent)
    }

    pub fn has_texture_cube_map_array(&self) -> bool {
        self.has(Extension::ARB_texture_cube_map_array)
            || self.has(Extension::EXT_texture_cube_map_array)
            || self.has(Extension::OES_texture_cube_map_array)
            || self.is_version(400, 320)
    }

    pub fn has_shader_image_load_store(&self) -> bool {
        self.has(Extension::ARB_shader_image_load_store) || self.is_version(420, 310)
    }

    pub fn has_bindless(&self) -> bool {
        self.has(Extension::ARB_bindless_texture)
    }

    pub fn has_implicit_conversions(&self) -> bool {
        self.has(Extension::EXT_shader_implicit_conversions) || self.is_version(120, 0)
    }

    pub fn has_implicit_uint_to_int_conversion(&self) -> bool {
        self.has(Extension::ARB_gpu_shader5)
            || self.has(Extension::MESA_shader_integer_functions)
            || self.has(Extension::EXT_shader_implicit_conversions)
            || self.is_version(400, 0)
    }

    /// The part of the state that [`uam_types::Type::can_implicitly_convert_to`] needs.
    pub fn conversion_rules(&self) -> ConversionRules {
        ConversionRules {
            implicit: self.has_implicit_conversions(),
            int_to_uint: self.has_implicit_uint_to_int_conversion(),
            double: self.has_double(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages() {
        let mut state = State::new(Stage::Vertex);
        let loc = Loc {
            first_line: 3,
            first_column: 7,
            ..Loc::default()
        };
        assert!(!state.check_bitwise_operations_allowed(loc));
        assert!(!state.check_version(0, 310, loc, "x"));
        state.warnings_enabled = false;
        state.warning(loc, "not there");
        assert!(state.error);
        assert_eq!(
            state.info_log,
            "0:3(7): error: bit-wise operations are forbidden in GLSL 1.10 (GLSL 1.30 or GLSL ES 3.00 required)\n\
             0:3(7): error: x in GLSL 1.10 (GLSL ES 3.10 required)\n"
        );
    }
}
