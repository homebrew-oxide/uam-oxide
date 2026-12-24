// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! What the qualifiers of a declaration do to a variable.

use uam_ast::Extension::*;
use uam_ast::{
    ArraySpecifier, Expr, ExprKind, Flags, FullType, LayoutExpr, Loc, Qualifier, TypeSpecifier,
};
use uam_ir::{VarId, VarMode};
use uam_types::slots::{frag_result, varying_slot, vert_attrib};
use uam_types::{BaseType, DepthLayout, InterpMode, Precision, Stage, Type, context};

use crate::Hir;
use crate::expr::has_sequence;

/// OpenGL numbers of the formats that can be read and written in OpenGL ES.
const GL_R32F: u32 = 0x822e;
const GL_R32I: u32 = 0x8235;
const GL_R32UI: u32 = 0x8236;

/// The words for the qualifiers in the messages about those that do not fit, in their order.
#[doc(alias = "validate_flags")]
const FLAG_WORDS: &[(Flags, &str)] = &[
    (Flags::INVARIANT, "invariant"),
    (Flags::PRECISE, "precise"),
    (Flags::CONSTANT, "constant"),
    (Flags::ATTRIBUTE, "attribute"),
    (Flags::VARYING, "varying"),
    (Flags::IN, "in"),
    (Flags::OUT, "out"),
    (Flags::CENTROID, "centroid"),
    (Flags::SAMPLE, "sample"),
    (Flags::PATCH, "patch"),
    (Flags::UNIFORM, "uniform"),
    (Flags::BUFFER, "buffer"),
    (Flags::SHARED_STORAGE, "shared_storage"),
    (Flags::SMOOTH, "smooth"),
    (Flags::FLAT, "flat"),
    (Flags::NOPERSPECTIVE, "noperspective"),
    (Flags::ORIGIN_UPPER_LEFT, "origin_upper_left"),
    (Flags::PIXEL_CENTER_INTEGER, "pixel_center_integer"),
    (Flags::EXPLICIT_ALIGN, "align"),
    (Flags::EXPLICIT_COMPONENT, "component"),
    (Flags::EXPLICIT_LOCATION, "location"),
    (Flags::EXPLICIT_INDEX, "index"),
    (Flags::EXPLICIT_BINDING, "binding"),
    (Flags::EXPLICIT_OFFSET, "offset"),
    (Flags::DEPTH_TYPE, "depth_type"),
    (Flags::STD140, "std140"),
    (Flags::STD430, "std430"),
    (Flags::SHARED, "shared"),
    (Flags::PACKED, "packed"),
    (Flags::COLUMN_MAJOR, "column_major"),
    (Flags::ROW_MAJOR, "row_major"),
    (Flags::PRIM_TYPE, "prim_type"),
    (Flags::MAX_VERTICES, "max_vertices"),
    (Flags::LOCAL_SIZE, "local_size"),
    (Flags::LOCAL_SIZE_VARIABLE, "local_size_variable"),
    (Flags::EARLY_FRAGMENT_TESTS, "early_fragment_tests"),
    (Flags::EXPLICIT_IMAGE_FORMAT, "image_format"),
    (Flags::COHERENT, "coherent"),
    (Flags::VOLATILE, "_volatile"),
    (Flags::RESTRICT, "restrict_flag"),
    (Flags::READ_ONLY, "read_only"),
    (Flags::WRITE_ONLY, "write_only"),
    (Flags::INVOCATIONS, "invocations"),
    (Flags::STREAM, "stream"),
    (Flags::EXPLICIT_STREAM, "stream"),
    (Flags::EXPLICIT_XFB_OFFSET, "xfb_offset"),
    (Flags::XFB_BUFFER, "xfb_buffer"),
    (Flags::EXPLICIT_XFB_BUFFER, "xfb_buffer"),
    (Flags::XFB_STRIDE, "xfb_stride"),
    (Flags::EXPLICIT_XFB_STRIDE, "xfb_stride"),
    (Flags::VERTEX_SPACING, "vertex_spacing"),
    (Flags::ORDERING, "ordering"),
    (Flags::POINT_MODE, "point_mode"),
    (Flags::VERTICES, "vertices"),
    (Flags::SUBROUTINE, "subroutine"),
    (Flags::BLEND_SUPPORT, "blend_support"),
    (Flags::INNER_COVERAGE, "inner_coverage"),
    (Flags::BINDLESS_SAMPLER, "bindless_sampler"),
    (Flags::BINDLESS_IMAGE, "bindless_image"),
    (Flags::BOUND_SAMPLER, "bound_sampler"),
    (Flags::BOUND_IMAGE, "bound_image"),
    (Flags::POST_DEPTH_COVERAGE, "post_depth_coverage"),
    (Flags::PIXEL_INTERLOCK_ORDERED, "pixel_interlock_ordered"),
    (
        Flags::PIXEL_INTERLOCK_UNORDERED,
        "pixel_interlock_unordered",
    ),
    (Flags::SAMPLE_INTERLOCK_ORDERED, "sample_interlock_ordered"),
    (
        Flags::SAMPLE_INTERLOCK_UNORDERED,
        "sample_interlock_unordered",
    ),
    (Flags::NON_COHERENT, "noncoherent"),
];

fn interpolation_name(mode: InterpMode) -> &'static str {
    match mode {
        InterpMode::None => "no",
        InterpMode::Smooth => "smooth",
        InterpMode::Flat => "flat",
        InterpMode::NoPerspective => "noperspective",
    }
}

pub(crate) fn precision_qualifier_allowed(ty: Type) -> bool {
    let ty = ty.without_array();
    (ty.is_float() || ty.is_integer() || ty.contains_opaque()) && !ty.is_record()
}

/// The name of the type that `precision` sets the default for.
#[doc(alias = "get_type_name_for_precision_qualifier")]
fn precision_type_name(ty: Type) -> &'static str {
    match ty.base {
        BaseType::Float => "float",
        BaseType::Uint | BaseType::Int => "int",
        BaseType::AtomicUint => "atomic_uint",
        // The original forgets these images, so they never have a default.
        _ if ty.name.ends_with("imageCubeArray") => "",
        _ => ty.name,
    }
}

impl Hir<'_> {
    /// The value of a layout qualifier, 0 if there is none. Adds a message and gives nothing if it
    /// is no constant or negative.
    #[doc(alias = "process_qualifier_constant")]
    pub(crate) fn qualifier_constant(
        &mut self,
        loc: Loc,
        name: &str,
        value: Option<&Expr>,
    ) -> Option<u32> {
        let Some(e) = value else { return Some(0) };
        let unused = self.ir.new_list();
        let value = self.expr(unused, e).evaluate(&self.ir);
        let Some(value) = value.filter(|value| value.ty.is_integer()) else {
            self.error(
                loc,
                format_args!("{name} must be an integral constant expression"),
            );
            return None;
        };
        if value.i32(0) < 0 {
            let value = value.i32(0);
            self.error(
                loc,
                format_args!("{name} layout qualifier is invalid ({value} < 0)"),
            );
            return None;
        }
        Some(value.u32(0))
    }

    /// The value that a layout qualifier has in all declarations that set it.
    #[doc(alias = "process_qualifier_constant")]
    pub(crate) fn layout_constant(
        &mut self,
        name: &str,
        layout: Option<&LayoutExpr>,
        can_be_zero: bool,
    ) -> Option<u32> {
        let least = i32::from(!can_be_zero);
        let values = layout.map_or(Vec::new(), |layout| layout.values.borrow().clone());
        let mut result = None;
        for e in values {
            let unused = self.ir.new_list();
            let value = self.expr(unused, &e).evaluate(&self.ir);
            let Some(value) = value.filter(|value| value.ty.is_integer()) else {
                self.error(
                    e.loc,
                    format_args!("{name} must be an integral constant expression"),
                );
                return None;
            };
            let value = value.i32(0);
            if value < least {
                self.error(
                    e.loc,
                    format_args!("{name} layout qualifier is invalid ({value} < {least})"),
                );
                return None;
            }
            if let Some(previous) = result.filter(|&previous| previous != value) {
                self.error(
                    e.loc,
                    format_args!(
                        "{name} layout qualifier does not match previous declaration \
                         ({previous} vs {value})"
                    ),
                );
                return None;
            }
            result = Some(value);
        }
        Some(result.unwrap_or(0) as u32)
    }

    /// Adds a message about all qualifiers that are not in `allowed`.
    pub(crate) fn validate_flags(
        &mut self,
        loc: Loc,
        flags: Flags,
        allowed: Flags,
        message: &str,
        name: &str,
    ) -> bool {
        let bad = flags & !allowed;
        if bad.is_empty() {
            return true;
        }
        let words: String = FLAG_WORDS
            .iter()
            .filter(|(flag, _)| bad.has(*flag))
            .flat_map(|(_, word)| [" ", word])
            .collect();
        self.error(loc, format_args!("{message} '{name}':{words}\n"));
        false
    }

    /// The number in the brackets of an array, 0 if there is none or if it is wrong.
    #[doc(alias = "process_array_size")]
    fn array_size(&mut self, size: &Expr) -> u32 {
        if matches!(size.kind, ExprKind::UnsizedDim) {
            return 0;
        }
        let unused = self.ir.new_list();
        let value = self.expr(unused, size);
        let problem = if !value.ty().is_integer() {
            "array size must be integer type"
        } else if !value.ty().is_scalar() {
            "array size must be scalar type"
        } else {
            match value.evaluate(&self.ir) {
                Some(_) if self.state.is_version(120, 300) && has_sequence(size) => {
                    "array size must be a constant valued expression"
                }
                None => "array size must be a constant valued expression",
                Some(value) if value.i32(0) <= 0 => "array size must be > 0",
                Some(value) => return value.u32(0),
            }
        };
        self.error(size.loc, problem);
        0
    }

    #[doc(alias = "process_array_type")]
    pub(crate) fn array_type(
        &mut self,
        loc: Loc,
        base: Type,
        array: Option<&ArraySpecifier>,
    ) -> Type {
        let Some(array) = array else { return base };
        if base.is_array() && !self.state.check_arrays_of_arrays_allowed(loc) {
            return Type::ERROR;
        }
        array.dimensions.iter().rev().fold(base, |element, size| {
            let size = self.array_size(size);
            Type::array(element, size)
        })
    }

    /// The type that a specifier names, nothing if the shader does not know the name.
    #[doc(alias = "glsl_type")]
    pub(crate) fn specifier_type(&mut self, specifier: &TypeSpecifier) -> Option<Type> {
        let ty = match (specifier.ty, &specifier.structure) {
            (Some(ty), _) => Some(ty),
            (None, Some(structure)) => structure.ty.get(),
            (None, None) => self.symbols.ty(specifier.name?),
        }?;
        Some(self.array_type(specifier.loc, ty, specifier.array.as_deref()))
    }

    /// The type without its qualifiers, and its name.
    pub(crate) fn full_type(&mut self, ty: &FullType) -> (Option<Type>, Option<&'static str>) {
        ty.specifier.as_ref().map_or((None, None), |specifier| {
            (self.specifier_type(specifier), specifier.name)
        })
    }

    #[doc(alias = "select_gles_precision")]
    pub(crate) fn select_precision(&mut self, qual: Precision, ty: Type, loc: Loc) -> Precision {
        let mut precision = qual;
        if qual == Precision::None && precision_qualifier_allowed(ty) {
            let name = precision_type_name(ty.without_array());
            precision = self.symbols.default_precision(name);
            if precision == Precision::None {
                self.error(
                    loc,
                    format_args!(
                        "No precision specified in this scope for type `{}'",
                        ty.name
                    ),
                );
            }
        }
        if ty.is_atomic_uint() && precision != Precision::High {
            self.error(loc, "atomic_uint can only have highp precision qualifier");
        }
        precision
    }

    /// Whether the variable goes from one stage to the next one.
    #[doc(alias = "is_varying_var")]
    pub(crate) fn is_varying(&self, var: VarId) -> bool {
        let mode = self.ir[var].data.mode;
        match self.state.stage {
            Stage::Vertex => mode == VarMode::ShaderOut,
            Stage::Fragment => mode == VarMode::ShaderIn,
            _ => matches!(mode, VarMode::ShaderIn | VarMode::ShaderOut),
        }
    }

    pub(crate) fn is_allowed_invariant(&self, var: VarId) -> bool {
        self.is_varying(var)
            || self.state.is_version(130, 100)
                && self.state.stage == Stage::Fragment
                && self.ir[var].data.mode == VarMode::ShaderOut
    }

    /// `var` is the variable if the qualifier is not one of a block.
    pub(crate) fn validate_matrix_layout(&mut self, loc: Loc, ty: Type, var: Option<VarId>) {
        if var.is_some_and(|var| !self.ir[var].is_in_buffer_block()) {
            self.error(
                loc,
                "uniform block layout qualifiers row_major and column_major may not be applied to \
                 variables outside of uniform blocks",
            );
        } else if !ty.without_array().is_matrix() {
            self.warning(
                loc,
                "uniform block layout qualifiers row_major and column_major applied to non-matrix \
                 types may be rejected by older compilers",
            );
        }
    }

    pub(crate) fn validate_xfb_buffer(&mut self, loc: Loc, buffer: u32) -> bool {
        let max = context::MAX_TRANSFORM_FEEDBACK_BUFFERS;
        if buffer >= max {
            self.error(
                loc,
                format_args!(
                    "invalid xfb_buffer specified {buffer} is larger than \
                     MAX_TRANSFORM_FEEDBACK_BUFFERS - 1 ({}).",
                    max - 1
                ),
            );
        }
        buffer < max
    }

    /// `offset` is -1 if there is none.
    pub(crate) fn validate_xfb_offset(
        &mut self,
        loc: Loc,
        offset: i32,
        ty: Type,
        mut component_size: u32,
    ) -> bool {
        let base = ty.without_array();
        if offset != -1 && ty.is_unsized_array() {
            self.error(loc, "xfb_offset can't be used with unsized arrays.");
            return false;
        }
        if base.is_record() || base.is_interface() {
            for member in base.members() {
                if offset == -1 {
                    component_size = if member.ty.contains_double() { 8 } else { 4 };
                }
                self.validate_xfb_offset(loc, member.offset, member.ty, component_size);
            }
        }
        if offset == -1 {
            return true;
        }
        if !(offset as u32).is_multiple_of(component_size) {
            self.error(
                loc,
                format_args!(
                    "invalid qualifier xfb_offset={offset} must be a multiple of the first \
                     component size of the first qualified variable or block member. Or double if \
                     an aggregate that contains a double ({component_size})."
                ),
            );
            return false;
        }
        true
    }

    pub(crate) fn validate_stream(&mut self, loc: Loc, stream: u32) -> bool {
        let max = context::MAX_VERTEX_STREAMS;
        if stream >= max {
            self.error(
                loc,
                format_args!(
                    "invalid stream specified {stream} is larger than MAX_VERTEX_STREAMS - 1 ({}).",
                    max - 1
                ),
            );
        }
        stream < max
    }

    #[doc(alias = "apply_explicit_binding")]
    pub(crate) fn apply_binding(&mut self, loc: Loc, var: VarId, ty: Type, qual: &Qualifier) {
        if !qual.has(Flags::UNIFORM | Flags::BUFFER) {
            self.error(
                loc,
                "the \"binding\" qualifier only applies to uniforms and shader storage buffer \
                 objects",
            );
            return;
        }
        let Some(binding) = self.qualifier_constant(loc, "binding", qual.binding.as_deref()) else {
            return;
        };
        let elements = if ty.is_array() {
            ty.arrays_of_arrays_size()
        } else {
            1
        };
        let last = binding.wrapping_add(elements).wrapping_sub(1);
        let base = ty.without_array();
        let problem = if base.is_interface() {
            let (blocks, points, max) = if qual.has(Flags::UNIFORM) {
                ("UBOs", "UBO", context::MAX_UNIFORM_BUFFER_BINDINGS)
            } else {
                ("SSBOs", "SSBO", context::MAX_SHADER_STORAGE_BUFFER_BINDINGS)
            };
            (last >= max).then(|| {
                format!(
                    "layout(binding = {binding}) for {elements} {blocks} exceeds the maximum \
                     number of {points} binding points ({max})"
                )
            })
        } else if base.is_sampler() {
            let max = context::MAX_COMBINED_TEXTURE_IMAGE_UNITS;
            (last >= max).then(|| {
                format!(
                    "layout(binding = {binding}) for {elements} samplers exceeds the maximum \
                     number of texture image units ({max})"
                )
            })
        } else if base.contains_atomic() {
            let max = context::MAX_ATOMIC_BUFFER_BINDINGS;
            Some(format!(
                "layout(binding = {binding}) exceeds the maximum number of atomic counter buffer \
                 bindings ({max})"
            ))
        } else if base.is_image() && self.state.has_420pack_or_es31() {
            let max = context::MAX_IMAGE_UNITS;
            (last >= max).then(|| {
                let last = last as i32;
                format!("Image binding {last} exceeds the maximum number of image units ({max})")
            })
        } else {
            Some(
                "the \"binding\" qualifier only applies to uniform blocks, storage blocks, opaque \
                 variables, or arrays thereof"
                    .to_owned(),
            )
        };
        if let Some(problem) = problem {
            self.error(loc, problem);
            return;
        }
        let data = &mut self.ir[var].data;
        data.explicit_binding = true;
        data.binding = binding as i16;
    }

    fn validate_flat_input(
        &mut self,
        loc: Loc,
        interpolation: InterpMode,
        ty: Type,
        mode: VarMode,
    ) {
        if self.state.stage != Stage::Fragment
            || interpolation == InterpMode::Flat
            || mode != VarMode::ShaderIn
        {
            return;
        }
        for (bad, what) in [
            (
                self.state.is_version(130, 300) && ty.contains_integer(),
                "an integer",
            ),
            (self.state.has_double() && ty.contains_double(), "a double"),
            (
                self.state.has_bindless() && (ty.contains_sampler() || ty.contains_image()),
                "a bindless sampler (or image)",
            ),
        ] {
            if bad {
                self.error(
                    loc,
                    format_args!(
                        "if a fragment input is (or contains) {what}, then it must be qualified \
                         with 'flat'"
                    ),
                );
            }
        }
    }

    /// How the qualifiers interpolate a variable of this kind.
    #[doc(alias = "interpret_interpolation_qualifier")]
    pub(crate) fn interpolation(
        &mut self,
        qual: &Qualifier,
        ty: Type,
        mode: VarMode,
        loc: Loc,
    ) -> InterpMode {
        let interpolation = if qual.has(Flags::FLAT) {
            InterpMode::Flat
        } else if qual.has(Flags::NOPERSPECTIVE) {
            InterpMode::NoPerspective
        } else if qual.has(Flags::SMOOTH) {
            InterpMode::Smooth
        } else {
            InterpMode::None
        };
        let name = interpolation_name(interpolation);
        if self.state.is_version(130, 300) && interpolation != InterpMode::None {
            if !matches!(mode, VarMode::ShaderIn | VarMode::ShaderOut) {
                self.error(
                    loc,
                    format_args!(
                        "interpolation qualifier `{name}' can only be applied to shader inputs or \
                         outputs."
                    ),
                );
            }
            let what = match (self.state.stage, mode) {
                (Stage::Vertex, VarMode::ShaderIn) => Some("vertex shader inputs"),
                (Stage::Fragment, VarMode::ShaderOut) => Some("fragment shader outputs"),
                _ => None,
            };
            if let Some(what) = what {
                self.error(
                    loc,
                    format_args!("interpolation qualifier '{name}' cannot be applied to {what}"),
                );
            }
        }
        if self.state.is_version(130, 0)
            && interpolation != InterpMode::None
            && qual.has(Flags::VARYING)
        {
            let storage = if qual.has(Flags::CENTROID) {
                "centroid varying"
            } else {
                "varying"
            };
            self.error(
                loc,
                format_args!(
                    "qualifier '{name}' cannot be applied to the deprecated storage qualifier \
                     '{storage}'"
                ),
            );
        }
        self.validate_flat_input(loc, interpolation, ty, mode);
        interpolation
    }

    #[doc(alias = "apply_explicit_location")]
    fn apply_location(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        let location = qual.location.as_deref();
        let Some(location) = self.qualifier_constant(loc, "location", location) else {
            return;
        };
        let mode = self.ir[var].data.mode;
        let mode_name = self.ir[var].mode_string();
        if qual.has(Flags::UNIFORM) {
            if !self.state.check_explicit_uniform_location_allowed(loc) {
                return;
            }
            let count = self.ir[var].ty.uniform_locations();
            let max = context::MAX_USER_ASSIGNABLE_UNIFORM_LOCATIONS;
            if location.wrapping_add(count).wrapping_sub(1) >= max {
                let name = self.ir[var].name();
                self.error(
                    loc,
                    format_args!(
                        "location(s) consumed by uniform {name} >= MAX_UNIFORM_LOCATIONS ({max})"
                    ),
                );
                return;
            }
            self.ir[var].data.explicit_location = true;
            self.ir[var].data.location = location as i32;
            return;
        }

        let stage = self.state.stage;
        if stage == Stage::Compute {
            self.error(
                loc,
                "compute shader variables cannot be given explicit locations",
            );
            return;
        }
        if !matches!(mode, VarMode::ShaderIn | VarMode::ShaderOut) {
            self.error(
                loc,
                format_args!(
                    "{mode_name} cannot be given an explicit location in {} shader",
                    stage.name()
                ),
            );
            return;
        }
        let (is_allowed, first) = match (stage, mode) {
            (Stage::Vertex, VarMode::ShaderIn) => (
                self.state
                    .check_explicit_attrib_location_allowed(loc, mode_name),
                vert_attrib::GENERIC0,
            ),
            (Stage::Fragment, VarMode::ShaderOut) => (
                self.state
                    .check_explicit_attrib_location_allowed(loc, mode_name),
                frag_result::DATA0,
            ),
            _ => {
                let has_patches = !matches!(stage, Stage::Vertex | Stage::Fragment);
                let first = if has_patches && self.ir[var].data.patch {
                    varying_slot::PATCH0
                } else {
                    varying_slot::VAR0
                };
                (
                    self.state
                        .check_separate_shader_objects_allowed(loc, mode_name),
                    first,
                )
            }
        };
        if !is_allowed {
            return;
        }
        self.ir[var].data.explicit_location = true;
        self.ir[var].data.location = (location as i32).wrapping_add(first);
        if !qual.has(Flags::EXPLICIT_INDEX) {
            return;
        }
        if qual.is_subroutine_decl() {
            self.error(
                loc,
                "an index qualifier can only be used with subroutine functions",
            );
            return;
        }
        match self.qualifier_constant(loc, "index", qual.index.as_deref()) {
            Some(index @ 0..=1) => {
                self.ir[var].data.explicit_index = true;
                self.ir[var].data.index = index as u8;
            }
            Some(_) => self.error(loc, "explicit index may only be 0 or 1"),
            None => {}
        }
    }

    #[doc(alias = "validate_storage_for_sampler_image_types")]
    fn validate_opaque_storage(&mut self, var: VarId, loc: Loc) -> bool {
        use VarMode::*;
        let mode = self.ir[var].data.mode;
        let (is_valid, problem) = if self.state.has_bindless() {
            (
                matches!(
                    mode,
                    Auto | Uniform
                        | ShaderIn
                        | ShaderOut
                        | FunctionIn
                        | FunctionOut
                        | FunctionInout
                ),
                "bindless image/sampler variables may only be declared as shader inputs and \
                 outputs, as uniform variables, as temporary variables and as function parameters",
            )
        } else {
            (
                matches!(mode, Uniform | FunctionIn),
                "image/sampler variables may only be declared as function parameters or \
                 uniform-qualified global variables",
            )
        };
        if !is_valid {
            self.error(loc, problem);
        }
        is_valid
    }

    #[doc(alias = "validate_memory_qualifier_for_type")]
    pub(crate) fn validate_memory(&mut self, loc: Loc, qual: &Qualifier, ty: Type) -> bool {
        if ty.is_image() || qual.has(Flags::BUFFER) || !qual.has_memory() {
            return true;
        }
        self.error(
            loc,
            "memory qualifiers may only be applied in the declarations of image variables, buffer \
             variables, and shader storage blocks",
        );
        false
    }

    #[doc(alias = "validate_image_format_qualifier_for_type")]
    pub(crate) fn validate_image_format(&mut self, loc: Loc, qual: &Qualifier, ty: Type) -> bool {
        if ty.is_image() || !qual.has(Flags::EXPLICIT_IMAGE_FORMAT) {
            return true;
        }
        self.error(
            loc,
            "format layout qualifiers may only be applied to images",
        );
        false
    }

    #[doc(alias = "apply_image_qualifier_to_variable")]
    fn apply_image_qualifier(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        let ty = self.ir[var].ty.without_array();
        if !self.validate_image_format(loc, qual, ty)
            || !self.validate_memory(loc, qual, ty)
            || !ty.is_image()
            || !self.validate_opaque_storage(var, loc)
        {
            return;
        }
        let data = &mut self.ir[var].data;
        data.memory_read_only |= qual.has(Flags::READ_ONLY);
        data.memory_write_only |= qual.has(Flags::WRITE_ONLY);
        data.memory_coherent |= qual.has(Flags::COHERENT);
        data.memory_volatile |= qual.has(Flags::VOLATILE);
        data.memory_restrict |= qual.has(Flags::RESTRICT);
        let mode = data.mode;
        let has_format = qual.has(Flags::EXPLICIT_IMAGE_FORMAT);
        let format = if has_format { qual.image_format } else { 0 };
        data.image_format = format as u16;
        let is_one_way = data.memory_read_only || data.memory_write_only;
        if has_format {
            if mode == VarMode::FunctionIn {
                self.error(
                    loc,
                    "format qualifiers cannot be used on image function parameters",
                );
            }
            if qual.image_base_type != ty.sampled {
                self.error(
                    loc,
                    "format qualifier doesn't match the base data type of the image",
                );
            }
        } else if mode == VarMode::Uniform {
            if self.state.es_shader {
                self.error(
                    loc,
                    "all image uniforms must have a format layout qualifier",
                );
            } else if !qual.has(Flags::WRITE_ONLY) {
                self.error(
                    loc,
                    "image uniforms not qualified with `writeonly' must have a format layout \
                     qualifier",
                );
            }
        }
        if self.state.es_shader && !matches!(format, GL_R32F | GL_R32I | GL_R32UI) && !is_one_way {
            self.error(
                loc,
                "image variables of format other than r32f, r32i or r32ui must be qualified \
                 `readonly' or `writeonly'",
            );
        }
    }

    pub(crate) fn validate_array_dimensions(&mut self, ty: Type, loc: Loc) {
        let mut inner = ty.element();
        while let Some(ty) = inner {
            if ty.is_unsized_array() {
                self.error(loc, "only the outermost array dimension can be unsized");
                return;
            }
            inner = ty.element();
        }
    }

    #[doc(alias = "apply_bindless_qualifier_to_variable")]
    fn apply_bindless_qualifier(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        let has_sampler = self.ir[var].ty.contains_sampler();
        let has_image = self.ir[var].ty.contains_image();
        let samplers = Flags::BINDLESS_SAMPLER | Flags::BOUND_SAMPLER;
        let images = Flags::BINDLESS_IMAGE | Flags::BOUND_IMAGE;
        let problem = if qual.has(samplers | images) && !qual.has(Flags::UNIFORM) {
            "ARB_bindless_texture layout qualifiers can only be applied to default block uniforms \
             or variables with uniform storage"
        } else if qual.has(samplers) && !has_sampler {
            "bindless_sampler or bound_sampler can only be applied to sampler types"
        } else if qual.has(images) && !has_image {
            "bindless_image or bound_image can only be applied to image types"
        } else {
            if has_sampler || has_image {
                let data = &mut self.ir[var].data;
                data.bindless = qual.has(Flags::BINDLESS_SAMPLER | Flags::BINDLESS_IMAGE)
                    || self.state.bindless_sampler_specified
                    || self.state.bindless_image_specified;
                data.bound = qual.has(Flags::BOUND_SAMPLER | Flags::BOUND_IMAGE)
                    || self.state.bound_sampler_specified
                    || self.state.bound_image_specified;
            }
            return;
        };
        self.error(loc, problem);
    }

    fn redeclare_frag_coord(&mut self, qual: &Qualifier, loc: Loc) {
        let earlier = self.symbols.variable("gl_FragCoord");
        if earlier.is_some_and(|&earlier| self.ir[earlier].data.used)
            && !self.state.fs_redeclares_gl_fragcoord
        {
            self.error(
                loc,
                "gl_FragCoord used before its first redeclaration in fragment shader",
            );
        }
        let new = (
            qual.has(Flags::ORIGIN_UPPER_LEFT),
            qual.has(Flags::PIXEL_CENTER_INTEGER),
        );
        let old = (
            self.state.fs_origin_upper_left,
            self.state.fs_pixel_center_integer,
        );
        if self.state.fs_redeclares_gl_fragcoord && old != new {
            let text = |layout| match layout {
                (true, true) => "origin_upper_left, pixel_center_integer",
                (true, false) => "origin_upper_left",
                (false, true) => "pixel_center_integer",
                (false, false) => " ",
            };
            self.error(
                loc,
                format_args!(
                    "gl_FragCoord redeclared with different layout qualifiers ({}) and ({}) ",
                    text(old),
                    text(new)
                ),
            );
        }
        let state = &mut *self.state;
        (state.fs_origin_upper_left, state.fs_pixel_center_integer) = new;
        state.fs_redeclares_gl_fragcoord_with_no_layout_qualifiers = new == (false, false);
        state.fs_redeclares_gl_fragcoord = true;
    }

    fn apply_component(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        let component = qual.component.as_deref();
        let Some(component) = self.qualifier_constant(loc, "component", component) else {
            return;
        };
        let ty = self.ir[var].ty.without_array();
        let components = ty.component_slots();
        let last = component.wrapping_add(components).wrapping_sub(1);
        if ty.is_matrix() || ty.is_record() {
            self.error(
                loc,
                "component layout qualifier cannot be applied to a matrix, a structure, a block, \
                 or an array containing any of these.",
            );
        } else if components > 4 && ty.is_64bit() {
            self.error(
                loc,
                format_args!(
                    "component layout qualifier cannot be applied to dvec{}.",
                    components / 2
                ),
            );
        } else if component != 0 && last > 3 {
            self.error(loc, format_args!("component overflow ({last} > 3)"));
        } else if component == 1 && ty.is_64bit() {
            self.error(loc, "doubles cannot begin at component 1 or 3");
        } else {
            self.ir[var].data.explicit_component = true;
            self.ir[var].data.location_frac = component as u8;
        }
    }

    fn apply_xfb(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        if qual.has(Flags::OUT)
            && qual.has(Flags::XFB_BUFFER)
            && let Some(buffer) =
                self.qualifier_constant(loc, "xfb_buffer", qual.xfb_buffer.as_deref())
            && self.validate_xfb_buffer(loc, buffer)
        {
            let data = &mut self.ir[var].data;
            data.xfb_buffer = buffer;
            data.explicit_xfb_buffer |= qual.has(Flags::EXPLICIT_XFB_BUFFER);
        }
        let ty = self.ir[var].ty;
        let component_size = if ty.contains_double() { 8 } else { 4 };
        if qual.has(Flags::EXPLICIT_XFB_OFFSET)
            && let Some(offset) = self.qualifier_constant(loc, "xfb_offset", qual.offset.as_deref())
            && self.validate_xfb_offset(loc, offset as i32, ty, component_size)
        {
            self.ir[var].data.offset = offset;
            self.ir[var].data.explicit_xfb_offset = true;
        }
        if qual.has(Flags::EXPLICIT_XFB_STRIDE)
            && let Some(stride) =
                self.qualifier_constant(loc, "xfb_stride", qual.xfb_stride.as_deref())
        {
            self.ir[var].data.xfb_stride = stride;
            self.ir[var].data.explicit_xfb_stride = true;
        }
    }

    #[doc(alias = "apply_layout_qualifier_to_variable")]
    pub(crate) fn apply_layout_qualifier(&mut self, qual: &Qualifier, var: VarId, loc: Loc) {
        let name = self.ir[var].name();
        if name == "gl_FragCoord" {
            self.redeclare_frag_coord(qual, loc);
        }
        self.ir[var].data.pixel_center_integer = qual.has(Flags::PIXEL_CENTER_INTEGER);
        self.ir[var].data.origin_upper_left = qual.has(Flags::ORIGIN_UPPER_LEFT);
        if qual.has(Flags::ORIGIN_UPPER_LEFT | Flags::PIXEL_CENTER_INTEGER)
            && name != "gl_FragCoord"
        {
            let layout = if qual.has(Flags::ORIGIN_UPPER_LEFT) {
                "origin_upper_left"
            } else {
                "pixel_center_integer"
            };
            self.error(
                loc,
                format_args!(
                    "layout qualifier `{layout}' can only be applied to fragment shader input \
                     `gl_FragCoord'"
                ),
            );
        }
        if qual.has(Flags::EXPLICIT_LOCATION) {
            self.apply_location(qual, var, loc);
            if qual.has(Flags::EXPLICIT_COMPONENT) {
                self.apply_component(qual, var, loc);
            }
        } else if qual.has(Flags::EXPLICIT_INDEX) {
            if qual.subroutine_list.is_none() {
                self.error(loc, "explicit index requires explicit location");
            }
        } else if qual.has(Flags::EXPLICIT_COMPONENT) {
            self.error(loc, "explicit component requires explicit location");
        }
        if qual.has(Flags::EXPLICIT_BINDING) {
            self.apply_binding(loc, var, self.ir[var].ty, qual);
        }
        if self.state.stage == Stage::Geometry
            && qual.has(Flags::OUT)
            && qual.has(Flags::STREAM)
            && let Some(stream) = self.qualifier_constant(loc, "stream", qual.stream.as_deref())
            && self.validate_stream(loc, stream)
        {
            self.ir[var].data.stream = stream;
        }
        self.apply_xfb(qual, var, loc);

        let ty = self.ir[var].ty;
        let mode = self.ir[var].data.mode;
        if ty.contains_atomic() {
            if mode == VarMode::Uniform {
                // There is no binding point for atomic counters, so none can be there.
                self.error(loc, "atomic counters require explicit binding point");
            } else if mode != VarMode::FunctionIn {
                self.error(
                    loc,
                    "atomic counters may only be declared as function parameters or \
                     uniform-qualified global variables",
                );
            }
        }
        if ty.contains_sampler() && !self.validate_opaque_storage(var, loc) {
            return;
        }
        if qual.has_layout() && qual.has(Flags::ATTRIBUTE | Flags::VARYING) {
            let problem = "`layout' qualifier may not be used with `attribute' or `varying'";
            if self.state.has(ARB_fragment_coord_conventions) {
                self.warning(loc, problem);
            } else {
                self.error(loc, problem);
            }
        }
        if qual.has(Flags::DEPTH_TYPE) {
            if !self.has_conservative_depth() {
                self.error(
                    loc,
                    "extension GL_AMD_conservative_depth or GL_ARB_conservative_depth must be \
                     enabled to use depth layout qualifiers",
                );
            } else if name != "gl_FragDepth" {
                self.error(
                    loc,
                    "depth layout qualifiers can be applied only to gl_FragDepth",
                );
            }
        }
        self.ir[var].data.depth_layout = qual.depth_type;
        if qual.has(Flags::STD140 | Flags::STD430 | Flags::PACKED | Flags::SHARED) {
            self.error(
                loc,
                "uniform and shader storage block layout qualifiers std140, std430, packed, and \
                 shared can only be applied to uniform or shader storage blocks, not members",
            );
        }
        if qual.has(Flags::ROW_MAJOR | Flags::COLUMN_MAJOR) {
            self.validate_matrix_layout(loc, ty, Some(var));
        }
        for (flag, layout) in [
            (Flags::EARLY_FRAGMENT_TESTS, "early_fragment_tests"),
            (Flags::INNER_COVERAGE, "inner_coverage"),
            (Flags::POST_DEPTH_COVERAGE, "post_depth_coverage"),
        ] {
            if qual.has(flag) {
                self.error(
                    loc,
                    format_args!(
                        "{layout} layout qualifier only valid in fragment shader input layout \
                         declaration."
                    ),
                );
            }
        }
        if self.state.has_bindless() {
            self.apply_bindless_qualifier(qual, var, loc);
        }
        if qual.has(
            Flags::PIXEL_INTERLOCK_ORDERED
                | Flags::PIXEL_INTERLOCK_UNORDERED
                | Flags::SAMPLE_INTERLOCK_ORDERED
                | Flags::SAMPLE_INTERLOCK_UNORDERED,
        ) {
            self.error(
                loc,
                "interlock layout qualifiers: pixel_interlock_ordered, pixel_interlock_unordered, \
                 sample_interlock_ordered and sample_interlock_unordered, only valid in fragment \
                 shader input layout declaration.",
            );
        }
        let is_relative = qual.has(Flags::VIEWPORT_RELATIVE);
        if name == "gl_Layer" {
            if self.state.redeclares_gl_layer && self.state.layer_viewport_relative != is_relative {
                self.error(
                    loc,
                    "gl_Layer redeclaration with different viewport_relative setting than earlier",
                );
            }
            self.state.redeclares_gl_layer = true;
            self.state.layer_viewport_relative |= is_relative;
        } else if is_relative {
            self.error(
                loc,
                "viewport_relative qualifier can only be applied to gl_Layer.",
            );
        }
    }

    pub(crate) fn has_conservative_depth(&self) -> bool {
        self.state.is_version(420, 0)
            || self.state.has(AMD_conservative_depth)
            || self.state.has(ARB_conservative_depth)
    }

    fn check_varying_type(&mut self, ty: Type, loc: Loc) {
        use BaseType::*;
        match ty.without_array().base {
            Float | Double | Uint64 | Int64 => {}
            Uint | Int if self.state.is_version(130, 300) => {}
            Uint | Int => {
                let version = self.state.version();
                self.error(
                    loc,
                    format_args!("varying variables must be of base type float in {version}"),
                );
            }
            Struct if self.state.is_version(150, 300) => {}
            Struct => self.error(loc, "varying variables may not be of type struct"),
            Sampler | Image if self.state.has_bindless() => {}
            _ => self.error(loc, "illegal type for a varying variable"),
        }
    }

    /// The mode that a variable gets from its qualifiers, if they say something about it.
    fn storage_mode(&self, qual: &Qualifier, is_parameter: bool) -> Option<VarMode> {
        let stage = self.state.stage;
        let is_varying = |stages: Stage| qual.has(Flags::VARYING) && stage == stages;
        let choose = |parameter, global| Some(if is_parameter { parameter } else { global });
        let (is_in, is_out) = (qual.has(Flags::IN), qual.has(Flags::OUT));
        if is_in && is_out {
            choose(VarMode::FunctionInout, VarMode::ShaderOut)
        } else if is_in {
            choose(VarMode::FunctionIn, VarMode::ShaderIn)
        } else if qual.has(Flags::ATTRIBUTE) || is_varying(Stage::Fragment) {
            Some(VarMode::ShaderIn)
        } else if is_out {
            choose(VarMode::FunctionOut, VarMode::ShaderOut)
        } else if is_varying(Stage::Vertex) {
            Some(VarMode::ShaderOut)
        } else if qual.has(Flags::UNIFORM) {
            Some(VarMode::Uniform)
        } else if qual.has(Flags::BUFFER) {
            Some(VarMode::ShaderStorage)
        } else if qual.has(Flags::SHARED_STORAGE) {
            Some(VarMode::ShaderShared)
        } else {
            None
        }
    }

    #[doc(alias = "apply_type_qualifier_to_variable")]
    pub(crate) fn apply_type_qualifier(
        &mut self,
        qual: &Qualifier,
        var: VarId,
        loc: Loc,
        is_parameter: bool,
    ) {
        let name = self.ir[var].name();
        let stage = self.state.stage;
        for (flag, word) in [(Flags::INVARIANT, "invariant"), (Flags::PRECISE, "precise")] {
            if !qual.has(flag) {
                continue;
            }
            let data = &mut self.ir[var].data;
            if data.used {
                self.error(
                    loc,
                    format_args!(
                        "variable `{name}' may not be redeclared `{word}' after being used"
                    ),
                );
            } else if flag == Flags::INVARIANT {
                data.explicit_invariant = true;
                data.invariant = true;
            } else {
                data.precise = true;
            }
        }
        if qual.is_subroutine_decl() && !qual.has(Flags::UNIFORM) {
            self.error(
                loc,
                "`subroutine' may only be applied to uniforms, subroutine type declarations, or \
                 function definitions",
            );
        }
        let data = &mut self.ir[var].data;
        data.read_only |= qual.has(Flags::CONSTANT | Flags::ATTRIBUTE | Flags::UNIFORM)
            || qual.has(Flags::VARYING) && stage == Stage::Fragment;
        data.centroid |= qual.has(Flags::CENTROID);
        data.sample |= qual.has(Flags::SAMPLE);
        if self.state.es_shader {
            let precision = self.select_precision(qual.precision, self.ir[var].ty, loc);
            self.ir[var].data.precision = precision;
        }
        self.ir[var].data.patch |= qual.has(Flags::PATCH);
        if qual.has(Flags::ATTRIBUTE) && stage != Stage::Vertex {
            self.ir[var].ty = Type::ERROR;
            self.error(
                loc,
                format_args!(
                    "`attribute' variables may not be declared in the {} shader",
                    stage.name()
                ),
            );
        }
        if qual.has(Flags::PRIM_TYPE) {
            self.error(
                loc,
                "Primitive type may only be specified on GS input or output layout declaration, \
                 not on variables.",
            );
        }
        if is_parameter && qual.has(Flags::CONSTANT) && qual.has(Flags::OUT) {
            self.error(
                loc,
                "`const' may not be applied to `out' or `inout' function parameters",
            );
        }
        if let Some(mode) = self.storage_mode(qual, is_parameter) {
            self.ir[var].data.mode = mode;
        }
        // No shader can turn on framebuffer fetch.
        if qual.has(Flags::NON_COHERENT) {
            self.error(
                loc,
                "invalid layout(noncoherent) qualifier not part of framebuffer fetch output \
                 declaration",
            );
        }
        let is_varying = self.is_varying(var);
        let ty = self.ir[var].ty;
        if !is_parameter && is_varying {
            if stage == Stage::Compute {
                self.error(
                    loc,
                    "user-defined input and output variables are not permitted in compute shaders",
                );
            }
            self.check_varying_type(ty, loc);
        }
        let data = &mut self.ir[var].data;
        if self.state.all_invariant && data.mode == VarMode::ShaderOut {
            data.explicit_invariant = true;
            data.invariant = true;
        }
        let mode = data.mode;
        self.ir[var].data.interpolation = self.interpolation(qual, ty, mode, loc);
        if qual.has(Flags::SAMPLE) && (!is_varying || qual.has(Flags::ATTRIBUTE | Flags::VARYING)) {
            self.error(
                loc,
                "sample qualifier may only be used on `in` or `out` variables between shader stages",
            );
        }
        if qual.has(Flags::CENTROID) && !is_varying {
            self.error(
                loc,
                "centroid qualifier may only be used with `in', `out' or `varying' variables \
                 between shader stages",
            );
        }
        if qual.has(Flags::SHARED_STORAGE) && stage != Stage::Compute {
            self.error(
                loc,
                "the shared storage qualifiers can only be used with compute shaders",
            );
        }
        self.apply_image_qualifier(qual, var, loc);
    }
}

/// The name of a depth layout in messages.
pub(crate) fn depth_layout_string(layout: DepthLayout) -> &'static str {
    match layout {
        DepthLayout::None => "",
        DepthLayout::Any => "depth_any",
        DepthLayout::Greater => "depth_greater",
        DepthLayout::Less => "depth_less",
        DepthLayout::Unchanged => "depth_unchanged",
    }
}
