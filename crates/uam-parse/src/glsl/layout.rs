// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

//! The words that can stand in `layout()`.

use std::rc::Rc;

use uam_ast::*;
use uam_types::{BaseType, DepthLayout, Stage, TessSpacing, gl};

use super::Parser;
use super::qualifier::flag;
use crate::lr::Abort;

struct ImageFormat {
    name: &'static str,
    number: u32,
    base_type: BaseType,
    /// Whether OpenGL ES 3.1 has it.
    is_es: bool,
}

const fn format(name: &'static str, number: u32, base_type: BaseType, is_es: bool) -> ImageFormat {
    ImageFormat {
        name,
        number,
        base_type,
        is_es,
    }
}

const IMAGE_FORMATS: &[ImageFormat] = &[
    format("rgba32f", gl::RGBA32F, BaseType::Float, true),
    format("rgba16f", gl::RGBA16F, BaseType::Float, true),
    format("rg32f", gl::RG32F, BaseType::Float, false),
    format("rg16f", gl::RG16F, BaseType::Float, false),
    format("r11f_g11f_b10f", gl::R11F_G11F_B10F, BaseType::Float, false),
    format("r32f", gl::R32F, BaseType::Float, true),
    format("r16f", gl::R16F, BaseType::Float, false),
    format("rgba32ui", gl::RGBA32UI, BaseType::Uint, true),
    format("rgba16ui", gl::RGBA16UI, BaseType::Uint, true),
    format("rgb10_a2ui", gl::RGB10_A2UI, BaseType::Uint, false),
    format("rgba8ui", gl::RGBA8UI, BaseType::Uint, true),
    format("rg32ui", gl::RG32UI, BaseType::Uint, false),
    format("rg16ui", gl::RG16UI, BaseType::Uint, false),
    format("rg8ui", gl::RG8UI, BaseType::Uint, false),
    format("r32ui", gl::R32UI, BaseType::Uint, true),
    format("r16ui", gl::R16UI, BaseType::Uint, false),
    format("r8ui", gl::R8UI, BaseType::Uint, false),
    format("rgba32i", gl::RGBA32I, BaseType::Int, true),
    format("rgba16i", gl::RGBA16I, BaseType::Int, true),
    format("rgba8i", gl::RGBA8I, BaseType::Int, true),
    format("rg32i", gl::RG32I, BaseType::Int, false),
    format("rg16i", gl::RG16I, BaseType::Int, false),
    format("rg8i", gl::RG8I, BaseType::Int, false),
    format("r32i", gl::R32I, BaseType::Int, true),
    format("r16i", gl::R16I, BaseType::Int, false),
    format("r8i", gl::R8I, BaseType::Int, false),
    format("rgba16", gl::RGBA16, BaseType::Float, false),
    format("rgb10_a2", gl::RGB10_A2, BaseType::Float, false),
    format("rgba8", gl::RGBA8, BaseType::Float, true),
    format("rg16", gl::RG16, BaseType::Float, false),
    format("rg8", gl::RG8, BaseType::Float, false),
    format("r16", gl::R16, BaseType::Float, false),
    format("r8", gl::R8, BaseType::Float, false),
    format("rgba16_snorm", gl::RGBA16_SNORM, BaseType::Float, false),
    format("rgba8_snorm", gl::RGBA8_SNORM, BaseType::Float, true),
    format("rg16_snorm", gl::RG16_SNORM, BaseType::Float, false),
    format("rg8_snorm", gl::RG8_SNORM, BaseType::Float, false),
    format("r16_snorm", gl::R16_SNORM, BaseType::Float, false),
    format("r8_snorm", gl::R8_SNORM, BaseType::Float, false),
];

/// The bit of an advanced blend equation. The names have no `blend_support_`.
#[doc(alias = "gl_advanced_blend_mode")]
fn blend_mode(name: &str) -> Option<u32> {
    const NAMES: [&str; 15] = [
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "colordodge",
        "colorburn",
        "hardlight",
        "softlight",
        "difference",
        "exclusion",
        "hsl_hue",
        "hsl_saturation",
        "hsl_color",
        "hsl_luminosity",
    ];
    if name == "all_equations" {
        return Some((1 << NAMES.len()) - 1);
    }
    let bit = NAMES.iter().position(|mode| *mode == name)?;
    Some(1 << bit)
}

fn interlock(name: &str) -> Option<Flags> {
    match name {
        "pixel_interlock_ordered" => Some(Flags::PIXEL_INTERLOCK_ORDERED),
        "pixel_interlock_unordered" => Some(Flags::PIXEL_INTERLOCK_UNORDERED),
        "sample_interlock_ordered" => Some(Flags::SAMPLE_INTERLOCK_ORDERED),
        "sample_interlock_unordered" => Some(Flags::SAMPLE_INTERLOCK_UNORDERED),
        _ => None,
    }
}

impl Parser<'_> {
    /// Only OpenGL ES cares about upper and lower case here.
    #[doc(alias = "match_layout_qualifier")]
    fn layout_key(&self, name: &str) -> String {
        if self.state.es_shader {
            name.into()
        } else {
            name.to_ascii_lowercase()
        }
    }

    fn unknown_layout<T>(&mut self, loc: Loc, name: &str) -> Result<T, Abort> {
        self.fail(loc, format_args!("unrecognized layout identifier `{name}'"))
    }

    /// Adds an error if `allowed` is not true.
    fn layout_error(&mut self, allowed: bool, loc: Loc, message: impl std::fmt::Display) {
        if !allowed {
            self.state.error(loc, message);
        }
    }

    /// A word without a value.
    pub fn layout_word(&mut self, loc: Loc, name: &str) -> Result<Box<Qualifier>, Abort> {
        let key = self.layout_key(name);
        let key = key.as_str();
        let state = &mut self.state;
        let mut q = flag(Flags::NONE);

        if state.has(Extension::ARB_fragment_coord_conventions) || state.is_version(150, 0) {
            q.flags = match key {
                "origin_upper_left" => Flags::ORIGIN_UPPER_LEFT,
                "pixel_center_integer" => Flags::PIXEL_CENTER_INTEGER,
                _ => Flags::NONE,
            };
            if !q.flags.is_empty() {
                let extension = Extension::ARB_fragment_coord_conventions;
                if state.extensions.warns(extension) {
                    let message = format_args!(
                        "GL_ARB_fragment_coord_conventions layout identifier `{name}' used"
                    );
                    state.warning(loc, message);
                }
                return Ok(q);
            }
        }

        if state.has(Extension::AMD_conservative_depth)
            || state.has(Extension::ARB_conservative_depth)
            || state.is_version(420, 0)
        {
            q.depth_type = match key {
                "depth_any" => DepthLayout::Any,
                "depth_greater" => DepthLayout::Greater,
                "depth_less" => DepthLayout::Less,
                "depth_unchanged" => DepthLayout::Unchanged,
                _ => DepthLayout::None,
            };
            if q.depth_type != DepthLayout::None {
                q.flags = Flags::DEPTH_TYPE;
                for extension in [
                    Extension::AMD_conservative_depth,
                    Extension::ARB_conservative_depth,
                ] {
                    if state.extensions.warns(extension) {
                        let message = format_args!(
                            "GL_{} layout qualifier `{name}' is used",
                            extension.name()
                        );
                        state.warning(loc, message);
                    }
                }
                return Ok(q);
            }
        }

        if state.has_uniform_buffer_objects() {
            q.flags = match key {
                "std140" => Flags::STD140,
                "shared" => Flags::SHARED,
                "std430" => Flags::STD430,
                "column_major" => Flags::COLUMN_MAJOR,
                // Some versions have these two as keywords, but only in lower case.
                "row_major" => Flags::ROW_MAJOR,
                "packed" => Flags::PACKED,
                _ => Flags::NONE,
            };
            if !q.flags.is_empty() {
                if state.extensions.warns(Extension::ARB_uniform_buffer_object) {
                    let message = format_args!(
                        "#version 140 / GL_ARB_uniform_buffer_object layout qualifier `{name}' \
                         is used"
                    );
                    state.warning(loc, message);
                }
                return Ok(q);
            }
        }

        q.prim_type = match key {
            "points" => gl::POINTS,
            "lines" => gl::LINES,
            "lines_adjacency" => gl::LINES_ADJACENCY,
            "line_strip" => gl::LINE_STRIP,
            "triangles" => gl::TRIANGLES,
            "triangles_adjacency" => gl::TRIANGLES_ADJACENCY,
            "triangle_strip" => gl::TRIANGLE_STRIP,
            "quads" => gl::QUADS,
            "isolines" => gl::ISOLINES,
            _ => gl::NONE,
        };
        // `points` has the number 0 too.
        if q.prim_type != gl::NONE || key == "points" {
            q.flags = Flags::PRIM_TYPE;
            let has_tessellation = state.has_tessellation_shader();
            if matches!(key, "quads" | "isolines") {
                let message = format!(
                    "primitive mode qualifier `{name}' requires GLSL 4.00 or \
                     ARB_tessellation_shader"
                );
                self.layout_error(has_tessellation, loc, message);
            } else {
                let allowed = has_tessellation || state.has_geometry_shader();
                let message = format!("#version 150 layout qualifier `{name}' used");
                self.layout_error(allowed, loc, message);
            }
            return Ok(q);
        }

        if state.has_shader_image_load_store()
            && let Some(format) = IMAGE_FORMATS.iter().find(|format| format.name == key)
        {
            let es = if format.is_es { 310 } else { 0 };
            if state.is_version(130, es)
                || (!format.is_es && state.has(Extension::NV_image_formats))
            {
                q.flags = Flags::EXPLICIT_IMAGE_FORMAT;
                q.image_format = format.number;
                q.image_base_type = format.base_type;
                return Ok(q);
            }
        }

        if let Some(flags) = interlock(key) {
            if state.stage != Stage::Fragment {
                let message = "interlock layout qualifiers: pixel_interlock_ordered, \
                               pixel_interlock_unordered, sample_interlock_ordered and \
                               sample_interlock_unordered, only valid in fragment shader input \
                               layout declaration.";
                state.error(loc, message);
            } else if !state.has(Extension::ARB_fragment_shader_interlock)
                && !state.has(Extension::NV_fragment_shader_interlock)
            {
                let message = "interlock layout qualifier present, but the \
                               GL_ARB_fragment_shader_interlock or \
                               GL_NV_fragment_shader_interlock extension is not enabled.";
                state.error(loc, message);
            } else {
                q.flags = flags;
                return Ok(q);
            }
        }

        if let Some(mode) = key.strip_prefix("blend_support_").and_then(blend_mode) {
            q.flags = Flags::BLEND_SUPPORT;
            state.fs_blend_support |= mode;
            let allowed =
                state.has(Extension::KHR_blend_equation_advanced) || state.is_version(0, 320);
            let is_fragment = state.stage == Stage::Fragment;
            let message = "advanced blending layout qualifiers require ESSL 3.20 or \
                           KHR_blend_equation_advanced";
            self.layout_error(allowed, loc, message);
            let message = "advanced blending layout qualifiers only valid in fragment shaders";
            self.layout_error(is_fragment, loc, message);
            return Ok(q);
        }
        self.layout_flag(loc, name, key, q)
    }

    /// The words that only set a flag or a small value.
    fn layout_flag(
        &mut self,
        loc: Loc,
        name: &str,
        key: &str,
        mut q: Box<Qualifier>,
    ) -> Result<Box<Qualifier>, Abort> {
        let state = &mut self.state;
        let is_fragment = state.stage == Stage::Fragment;
        let has_tessellation = state.has_tessellation_shader();
        let has_images = state.has_shader_image_load_store();
        let has_bindless = state.has_bindless();
        match key {
            "early_fragment_tests" => {
                q.flags = Flags::EARLY_FRAGMENT_TESTS;
                let message =
                    "early_fragment_tests layout qualifier only valid in fragment shaders";
                self.layout_error(is_fragment, loc, message);
            }
            "inner_coverage" => {
                let allowed = state.has(Extension::INTEL_conservative_rasterization);
                let message = "inner_coverage layout qualifier only valid in fragment shaders";
                self.layout_error(is_fragment, loc, message);
                let message = "inner_coverage layout qualifier present, but the \
                               INTEL_conservative_rasterization extension is not enabled.";
                self.layout_error(allowed, loc, message);
                q.flags.set(Flags::INNER_COVERAGE, allowed);
            }
            "post_depth_coverage" => {
                let allowed = state.has(Extension::ARB_post_depth_coverage)
                    || state.has(Extension::INTEL_conservative_rasterization);
                let message = "post_depth_coverage layout qualifier only valid in fragment shaders";
                self.layout_error(is_fragment, loc, message);
                let message = "post_depth_coverage layout qualifier present, but the \
                               GL_ARB_post_depth_coverage extension is not enabled.";
                self.layout_error(allowed, loc, message);
                q.flags.set(Flags::POST_DEPTH_COVERAGE, allowed);
            }
            "equal_spacing" | "fractional_odd_spacing" | "fractional_even_spacing" => {
                q.flags = Flags::VERTEX_SPACING;
                q.vertex_spacing = match key {
                    "equal_spacing" => TessSpacing::Equal,
                    "fractional_odd_spacing" => TessSpacing::FractionalOdd,
                    _ => TessSpacing::FractionalEven,
                };
                let message = format_args!(
                    "vertex spacing qualifier `{name}' requires GLSL 4.00 or \
                     ARB_tessellation_shader"
                );
                self.layout_error(has_tessellation, loc, message);
            }
            "cw" | "ccw" => {
                q.flags = Flags::ORDERING;
                q.ordering = if key == "cw" { gl::CW } else { gl::CCW };
                let message = format_args!(
                    "ordering qualifier `{name}' requires GLSL 4.00 or ARB_tessellation_shader"
                );
                self.layout_error(has_tessellation, loc, message);
            }
            "point_mode" => {
                q.flags = Flags::POINT_MODE;
                q.point_mode = true;
                let message =
                    "qualifier `point_mode' requires GLSL 4.00 or ARB_tessellation_shader";
                self.layout_error(has_tessellation, loc, message);
            }
            "local_size_variable" => {
                q.flags = Flags::LOCAL_SIZE_VARIABLE;
                let allowed = state.has(Extension::ARB_compute_variable_group_size);
                let message = "qualifier `local_size_variable` requires \
                               ARB_compute_variable_group_size";
                self.layout_error(allowed, loc, message);
            }
            "noncoherent" if state.has(Extension::EXT_shader_framebuffer_fetch_non_coherent) => {
                q.flags = Flags::NON_COHERENT;
            }
            "viewport_relative" if !is_fragment => {
                q.flags = Flags::VIEWPORT_RELATIVE;
                let extension = Extension::NV_viewport_array2;
                let warns = state.extensions.warns(extension);
                let allowed = state.has(extension);
                let message = format_args!("qualifier `{name}' requires GL_NV_viewport_array2");
                self.layout_error(allowed, loc, message);
                if warns {
                    let message =
                        format_args!("GL_NV_viewport_array2 layout identifier `{name}' used");
                    self.state.warning(loc, message);
                }
            }
            _ => {
                q.flags = match key {
                    "bindless_sampler" => Flags::BINDLESS_SAMPLER,
                    "bound_sampler" => Flags::BOUND_SAMPLER,
                    "bindless_image" if has_images => Flags::BINDLESS_IMAGE,
                    "bound_image" if has_images => Flags::BOUND_IMAGE,
                    _ => return self.unknown_layout(loc, name),
                };
                let message = format_args!("qualifier `{name}` requires ARB_bindless_texture");
                self.layout_error(has_bindless, loc, message);
            }
        }
        if q.flags.is_empty() {
            return self.unknown_layout(loc, name);
        }
        Ok(q)
    }

    /// A word with a value.
    pub fn layout_value(
        &mut self,
        loc: Loc,
        name: &str,
        value_loc: Loc,
        value: Expr,
    ) -> Result<Box<Qualifier>, Abort> {
        let key = self.layout_key(name);
        let key = key.as_str();
        let state = &mut self.state;
        let has_enhanced_layouts = state.has_enhanced_layouts();
        if !has_enhanced_layouts && !matches!(value.kind, ExprKind::Int(_) | ExprKind::Uint(_)) {
            let message =
                "compile-time constant expressions require GLSL 4.40 or ARB_enhanced_layouts";
            state.error(loc, message);
        }

        let mut q = Box::<Qualifier>::default();
        let values = |value| Some(Rc::new(LayoutExpr::new(loc, value)));
        match key {
            "align" | "component" if !has_enhanced_layouts => {
                let message =
                    format_args!("{key} qualifier requires GLSL 4.40 or ARB_enhanced_layouts");
                state.error(loc, message);
            }
            "align" => {
                q.flags = Flags::EXPLICIT_ALIGN;
                q.align = Some(Rc::new(value));
            }
            "location" => {
                q.flags = Flags::EXPLICIT_LOCATION;
                q.location = Some(Rc::new(value));
            }
            "component" => {
                q.flags = Flags::EXPLICIT_COMPONENT;
                q.component = Some(Rc::new(value));
            }
            "index" => {
                if state.es_shader && !state.has(Extension::EXT_blend_func_extended) {
                    let message = "index layout qualifier requires EXT_blend_func_extended";
                    return self.fail(value_loc, message);
                }
                q.flags = Flags::EXPLICIT_INDEX;
                q.index = Some(Rc::new(value));
            }
            "binding"
                if state.has_420pack_or_es31()
                    || state.has_atomic_counters()
                    || state.has_shader_storage_buffer_objects() =>
            {
                q.flags = Flags::EXPLICIT_BINDING;
                q.binding = Some(Rc::new(value));
            }
            "offset" if state.has_atomic_counters() || has_enhanced_layouts => {
                q.flags = Flags::EXPLICIT_OFFSET;
                q.offset = Some(Rc::new(value));
            }
            "max_vertices" => {
                q.flags = Flags::MAX_VERTICES;
                q.max_vertices = values(value);
                let allowed = state.has_geometry_shader();
                let message = "#version 150 max_vertices qualifier specified";
                self.layout_error(allowed, value_loc, message);
            }
            "stream"
                if state.stage == Stage::Geometry
                    && state.check_explicit_attrib_stream_allowed(value_loc) =>
            {
                q.flags = Flags::STREAM | Flags::EXPLICIT_STREAM;
                q.stream = Some(Rc::new(value));
            }
            "xfb_buffer" if has_enhanced_layouts => {
                q.flags = Flags::XFB_BUFFER | Flags::EXPLICIT_XFB_BUFFER;
                q.xfb_buffer = Some(Rc::new(value));
            }
            "xfb_offset" if has_enhanced_layouts => {
                q.flags = Flags::EXPLICIT_XFB_OFFSET;
                q.offset = Some(Rc::new(value));
            }
            "xfb_stride" if has_enhanced_layouts => {
                q.flags = Flags::XFB_STRIDE | Flags::EXPLICIT_XFB_STRIDE;
                q.xfb_stride = Some(Rc::new(value));
            }
            "local_size_x" | "local_size_y" | "local_size_z" => {
                if !state.has_compute_shader() {
                    let message = format_args!(
                        "{key} qualifier requires GLSL 4.30 or GLSL ES 3.10 or ARB_compute_shader"
                    );
                    return self.fail(value_loc, message);
                }
                let (index, flag) = match key {
                    "local_size_x" => (0, Flags::LOCAL_SIZE_X),
                    "local_size_y" => (1, Flags::LOCAL_SIZE_Y),
                    _ => (2, Flags::LOCAL_SIZE_Z),
                };
                q.flags = flag;
                q.local_size[index] = values(value);
            }
            "invocations" => {
                q.flags = Flags::INVOCATIONS;
                q.invocations = values(value);
                let allowed = state.is_version(400, 320)
                    || state.has(Extension::ARB_gpu_shader5)
                    || state.has(Extension::OES_geometry_shader)
                    || state.has(Extension::EXT_geometry_shader);
                let message = "GL_ARB_gpu_shader5 invocations qualifier specified";
                self.layout_error(allowed, value_loc, message);
            }
            "vertices" => {
                q.flags = Flags::VERTICES;
                q.vertices = values(value);
                let allowed = state.has_tessellation_shader();
                let message = "vertices qualifier requires GLSL 4.00 or ARB_tessellation_shader";
                self.layout_error(allowed, loc, message);
            }
            _ => {}
        }
        if q.flags.is_empty() {
            return self.unknown_layout(loc, name);
        }
        Ok(q)
    }
}
