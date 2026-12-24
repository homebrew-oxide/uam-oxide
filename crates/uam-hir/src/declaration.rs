// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Declarations of variables.

use uam_ast::Extension::*;
use uam_ast::{Declaration, DeclaratorList, Expr, ExprKind, Flags, FullType, Loc, Qualifier};
use uam_ir::{Constant, Declared, List, Rvalue, VarId, VarMode};
use uam_types::{BaseType, Precision, Stage, Type, context, types::intern};

use crate::Hir;
use crate::expr::{Assignment, has_sequence};
use crate::qualifier::{depth_layout_string, precision_qualifier_allowed};

/// Tells the lists in braces what they have to be.
#[doc(alias = "_mesa_ast_set_aggregate_type")]
pub(crate) fn set_aggregate_type(ty: Type, e: &Expr) {
    let ExprKind::Aggregate {
        items,
        constructor_type,
    } = &e.kind
    else {
        return;
    };
    constructor_type.set(Some(ty));
    for (i, item) in items.iter().enumerate() {
        let item_ty = if let Some(element) = ty.element() {
            element
        } else if ty.is_record() {
            let Some(member) = ty.members().get(i) else {
                return;
            };
            member.ty
        } else if ty.is_matrix() {
            ty.column_type()
        } else {
            return;
        };
        set_aggregate_type(item_ty, item);
    }
}

pub(crate) fn vertices_per_primitive(primitive: u32) -> u32 {
    const GL_POINTS: u32 = 0;
    const GL_LINES: u32 = 1;
    const GL_LINES_ADJACENCY: u32 = 0xa;
    const GL_TRIANGLES_ADJACENCY: u32 = 0xc;
    match primitive {
        GL_POINTS => 1,
        GL_LINES => 2,
        GL_LINES_ADJACENCY => 4,
        GL_TRIANGLES_ADJACENCY => 6,
        _ => 3,
    }
}

/// Which arrays have as many elements as a layout qualifier says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PerVertex {
    TessCtrlOutput,
    GeometryInput,
}

impl Hir<'_> {
    #[doc(alias = "validate_layout_qualifier_vertex_count")]
    fn validate_vertex_count(&mut self, loc: Loc, var: VarId, vertices: u32, what: PerVertex) {
        let ty = self.ir[var].ty;
        let (size, name) = match what {
            PerVertex::TessCtrlOutput => (
                &mut self.state.tcs_output_size,
                "tessellation control shader output",
            ),
            PerVertex::GeometryInput => (&mut self.state.gs_input_size, "geometry shader input"),
        };
        if let Some(element) = ty.element().filter(|_| ty.is_unsized_array()) {
            if vertices != 0 {
                self.ir[var].ty = Type::array(element, vertices);
            }
        } else if vertices != 0 && ty.length != vertices {
            self.error(
                loc,
                format_args!(
                    "{name} size contradicts previously declared layout (size is {}, but layout \
                     requires a size of {vertices})",
                    ty.length
                ),
            );
        } else if *size != 0 && ty.length != *size {
            let size = *size;
            self.error(
                loc,
                format_args!(
                    "{name} sizes are inconsistent (size is {}, but a previous declaration has \
                     size {size})",
                    ty.length
                ),
            );
        } else {
            *size = ty.length;
        }
    }

    /// How many vertices the layout qualifiers of a tessellation control shader ask for, 0 if they
    /// do not say it. Adds a message and gives nothing if they are wrong.
    fn tess_ctrl_vertices(&mut self, loc: Loc) -> Option<u32> {
        if !self.state.tcs_output_vertices_specified {
            return Some(0);
        }
        let vertices = self.state.out_qualifier.vertices.clone();
        let vertices = self.layout_constant("vertices", vertices.as_deref(), false)?;
        if vertices > context::MAX_PATCH_VERTICES {
            let vertices = vertices as i32;
            self.error(
                loc,
                format_args!("vertices ({vertices}) exceeds GL_MAX_PATCH_VERTICES"),
            );
            return None;
        }
        Some(vertices)
    }

    #[doc(alias = "handle_tess_ctrl_shader_output_decl")]
    pub(crate) fn declare_tess_ctrl_output(&mut self, loc: Loc, var: VarId) {
        let Some(vertices) = self.tess_ctrl_vertices(loc) else {
            return;
        };
        if self.ir[var].data.patch {
            return;
        }
        if !self.ir[var].ty.is_array() {
            self.error(loc, "tessellation control shader outputs must be arrays");
            return;
        }
        self.validate_vertex_count(loc, var, vertices, PerVertex::TessCtrlOutput);
    }

    #[doc(alias = "handle_tess_shader_input_decl")]
    pub(crate) fn declare_tess_input(&mut self, loc: Loc, var: VarId) {
        if self.ir[var].data.patch {
            return;
        }
        let vertices = context::MAX_PATCH_VERTICES;
        let ty = self.ir[var].ty;
        let Some(element) = ty.element() else {
            self.error(loc, "per-vertex tessellation shader inputs must be arrays");
            return;
        };
        if ty.is_unsized_array() {
            self.ir[var].ty = Type::array(element, vertices);
        } else if ty.length != vertices {
            self.error(
                loc,
                format_args!(
                    "per-vertex tessellation shader input arrays must be sized to \
                     gl_MaxPatchVertices ({vertices})."
                ),
            );
        }
    }

    #[doc(alias = "handle_geometry_shader_input_decl")]
    pub(crate) fn declare_geometry_input(&mut self, loc: Loc, var: VarId) {
        let vertices = if self.state.gs_input_prim_type_specified {
            vertices_per_primitive(self.state.in_qualifier.prim_type)
        } else {
            0
        };
        if self.ir[var].ty.is_array() {
            self.validate_vertex_count(loc, var, vertices, PerVertex::GeometryInput);
        }
    }

    pub(crate) fn validate_identifier(&mut self, name: &str, loc: Loc) {
        if name.starts_with("gl_") {
            self.error(
                loc,
                format_args!("identifier `{name}' uses reserved `gl_' prefix"),
            );
        } else if name.contains("__") {
            self.warning(
                loc,
                format_args!("identifier `{name}' uses reserved `__' string"),
            );
        }
    }

    /// Looks for a variable that the new one declares again. Gives that one, and whether there is
    /// one, or else the new one.
    #[doc(alias = "get_variable_being_redeclared")]
    pub(crate) fn redeclared(&mut self, var: VarId, loc: Loc, allow_all: bool) -> (VarId, bool) {
        let name = self.ir[var].name();
        let Some(&earlier) = self.symbols.variable(name) else {
            return (var, false);
        };
        if self.current_function.is_some() && !self.symbols.name_declared_this_scope(name) {
            return (var, false);
        }
        let new = self.ir[var].data;
        let old = self.ir[earlier].data;
        let is_implicit = old.how_declared == Declared::Implicitly;
        if is_implicit
            && old.mode != new.mode
            && !(old.mode == VarMode::SystemValue && new.mode == VarMode::ShaderIn)
        {
            self.error(
                loc,
                format_args!("redeclaration cannot change qualification of `{name}'"),
            );
        }
        let ty = self.ir[var].ty;
        let old_ty = self.ir[earlier].ty;
        if old_ty.is_unsized_array() && ty.is_array() && ty.element() == old_ty.element() {
            let size = ty.array_size();
            self.check_builtin_array_size(name, size as u32, loc);
            if size > 0 && size <= old.max_array_access {
                self.error(
                    loc,
                    format_args!(
                        "array size must be > {} due to previous access",
                        old.max_array_access as u32
                    ),
                );
            }
            self.ir[earlier].ty = ty;
        } else if old_ty != ty {
            self.error(
                loc,
                format_args!("redeclaration of `{name}' has incorrect type"),
            );
        } else if name == "gl_FragCoord"
            && (self.state.has(ARB_fragment_coord_conventions) || self.state.is_version(150, 0))
        {
            self.ir[earlier].data.origin_upper_left = new.origin_upper_left;
            self.ir[earlier].data.pixel_center_integer = new.pixel_center_integer;
        } else if self.state.is_version(130, 0)
            && matches!(
                name,
                "gl_FrontColor"
                    | "gl_BackColor"
                    | "gl_FrontSecondaryColor"
                    | "gl_BackSecondaryColor"
                    | "gl_Color"
                    | "gl_SecondaryColor"
            )
        {
            self.ir[earlier].data.interpolation = new.interpolation;
        } else if name == "gl_FragDepth" && self.has_conservative_depth() {
            if old.used {
                self.error(
                    loc,
                    "the first redeclaration of gl_FragDepth must appear before any use of \
                     gl_FragDepth",
                );
            }
            if old.depth_layout != Default::default() && old.depth_layout != new.depth_layout {
                self.error(
                    loc,
                    format_args!(
                        "gl_FragDepth: depth layout is declared here as '{}, but it was \
                         previously declared as '{}'",
                        depth_layout_string(new.depth_layout),
                        depth_layout_string(old.depth_layout)
                    ),
                );
            }
            self.ir[earlier].data.depth_layout = new.depth_layout;
        } else if !(allow_all
            || is_implicit && name == "gl_Layer" && self.state.has(NV_viewport_array2))
        {
            self.error(loc, format_args!("`{name}' redeclared"));
        }
        (earlier, true)
    }

    fn check_initializer(&mut self, var: VarId, loc: Loc) {
        let name = self.ir[var].name();
        let ty = self.ir[var].ty;
        let stage = self.state.stage;
        let is_global = self.current_function.is_none();
        let has_bindless = self.state.has_bindless();
        let opaque = |has_bindless| if has_bindless { "atomic" } else { "opaque" };
        match self.ir[var].data.mode {
            VarMode::Uniform => {
                let problem = format_args!("cannot initialize uniform {name}");
                self.state.check_version(120, 0, loc, problem);
            }
            VarMode::ShaderStorage => self.error(
                loc,
                format_args!("cannot initialize buffer variable {name}"),
            ),
            _ => {}
        }
        if ty.contains_atomic() || !has_bindless && ty.contains_opaque() {
            // The original has the two words in the wrong order.
            self.error(
                loc,
                format_args!("cannot initialize {name} variable {}", opaque(has_bindless)),
            );
        }
        match self.ir[var].data.mode {
            VarMode::ShaderIn if is_global => {
                let kind = if stage == Stage::Vertex {
                    "attribute"
                } else {
                    "varying"
                };
                self.error(
                    loc,
                    format_args!(
                        "cannot initialize {} shader input / {kind} {name}",
                        stage.name()
                    ),
                );
            }
            VarMode::ShaderOut if is_global => self.error(
                loc,
                format_args!("cannot initialize {} shader output {name}", stage.name()),
            ),
            _ => {}
        }
    }

    /// The value of an initializer that has to be a constant. Nothing if it cannot be used.
    fn constant_initializer(
        &mut self,
        var: VarId,
        name: &str,
        initializer: &Expr,
        qual: &Qualifier,
        lhs: &Rvalue,
        rhs: Rvalue,
    ) -> Option<Rvalue> {
        let loc = initializer.loc;
        let is_const = qual.has(Flags::CONSTANT);
        let ty = self.ir[var].ty;
        let zero = || is_const.then(|| Constant::zero(ty));
        let original = self.ir.copy_value(&rhs);
        let Some(rhs) = self.validate_assignment(loc, lhs, rhs, true) else {
            if !ty.is_numeric() {
                return Some(original);
            }
            self.ir[var].constant_value = zero();
            return zero().map(Rvalue::from);
        };
        let value = rhs.evaluate(&self.ir);
        let is_sequence = self.state.is_version(430, 300) && has_sequence(initializer);
        if let Some(value) = value.filter(|_| !is_sequence) {
            self.ir[var].constant_value = is_const.then(|| value.clone());
            return Some(value.into());
        }
        if !self.state.has_420pack() || self.current_function.is_none() {
            let mode = if is_const {
                "const"
            } else if qual.has(Flags::UNIFORM) {
                "uniform"
            } else {
                "global"
            };
            self.error(
                loc,
                format_args!(
                    "initializer of {mode} variable `{name}' must be a constant expression"
                ),
            );
            if ty.is_numeric() {
                self.ir[var].constant_value = zero();
            }
        }
        Some(rhs)
    }

    #[doc(alias = "process_initializer")]
    fn initialize(
        &mut self,
        to: List,
        var: VarId,
        name: &str,
        initializer: &Expr,
        ty: &FullType,
    ) -> Option<Rvalue> {
        let qual = &ty.qualifier;
        self.check_initializer(var, initializer.loc);
        set_aggregate_type(self.ir[var].ty, initializer);
        let lhs = Rvalue::from(self.ir.deref(var));
        let mut rhs = self.expr(to, initializer);
        if qual.has(Flags::CONSTANT | Flags::UNIFORM)
            || self.state.es_shader && self.current_function.is_none()
        {
            rhs = self.constant_initializer(var, name, initializer, qual, &lhs, rhs)?;
        }
        if rhs.ty().is_error() {
            return None;
        }
        let value = rhs.evaluate(&self.ir);
        let was_read_only = self.ir[var].data.read_only;
        if qual.has(Flags::CONSTANT) {
            self.ir[var].data.read_only = false;
        }
        let mut result = None;
        let mut initializer_ty = rhs.ty();
        let mut has_message = false;
        if !qual.has(Flags::UNIFORM) {
            (result, has_message) =
                self.do_assignment(to, None, lhs, rhs, Assignment::Initializer, ty.loc);
            initializer_ty = result.as_ref().map_or(Type::ERROR, Rvalue::ty);
        }
        let var = &mut self.ir[var];
        if !has_message {
            var.constant_initializer = value;
            var.data.has_initializer = true;
            var.ty = initializer_ty;
        }
        var.data.read_only = was_read_only;
        result
    }

    /// `invariant x;` and `precise x;`.
    fn qualify_again(&mut self, list: &DeclaratorList) {
        let loc = list.loc;
        let is_in_function = self.current_function.is_some();
        if list.invariant && is_in_function {
            self.error(
                loc,
                "all uses of `invariant' keyword must be at global scope",
            );
        }
        let word = if list.invariant {
            "invariant"
        } else {
            "precise"
        };
        for declaration in &list.declarations {
            let name = declaration.identifier;
            let Some(&var) = self.symbols.variable(name) else {
                self.error(
                    loc,
                    format_args!("undeclared variable `{name}' cannot be marked {word}"),
                );
                continue;
            };
            let var_name = self.ir[var].name();
            if list.invariant && !self.is_allowed_invariant(var) {
                self.error(
                    loc,
                    format_args!(
                        "`{name}' cannot be marked invariant; interfaces between shader stages \
                         only."
                    ),
                );
            } else if !list.invariant
                && is_in_function
                && !self.symbols.name_declared_this_scope(name)
            {
                self.error(
                    loc,
                    format_args!(
                        "variable `{var_name}' from an outer scope may not be redeclared \
                         `precise' in this scope"
                    ),
                );
            } else if self.ir[var].data.used {
                self.error(
                    loc,
                    format_args!(
                        "variable `{var_name}' may not be redeclared `{word}' after being used"
                    ),
                );
            } else if list.invariant {
                self.ir[var].data.explicit_invariant = true;
                self.ir[var].data.invariant = true;
            } else {
                self.ir[var].data.precise = true;
            }
        }
    }

    fn check_atomic_qualifiers(&mut self, qual: &Qualifier, loc: Loc) {
        if qual.has(Flags::EXPLICIT_BINDING)
            && qual.has(Flags::EXPLICIT_OFFSET)
            && self
                .qualifier_constant(loc, "binding", qual.binding.as_deref())
                .is_some()
        {
            self.qualifier_constant(loc, "offset", qual.offset.as_deref());
        }
        self.validate_flags(
            loc,
            qual.flags,
            Flags::EXPLICIT_BINDING | Flags::EXPLICIT_OFFSET | Flags::UNIFORM,
            "invalid layout qualifier for",
            "atomic_uint",
        );
    }

    /// A type without a variable, such as `struct S { int x; };`.
    fn check_empty_declaration(
        &mut self,
        loc: Loc,
        full: &FullType,
        ty: Option<Type>,
        type_name: &str,
    ) {
        let Some(ty) = ty else {
            self.error(
                loc,
                format_args!("invalid type `{type_name}' in empty declaration"),
            );
            return;
        };
        if ty.is_array() {
            if self.state.es_shader && ty.is_unsized_array() {
                self.error(loc, "array size must be explicitly or implicitly defined");
            }
            self.validate_array_dimensions(ty, loc);
        }
        if ty.is_atomic_uint() {
            return;
        }
        let has_structure = full
            .specifier
            .as_ref()
            .is_some_and(|specifier| specifier.structure.is_some());
        let precision = match full.qualifier.precision {
            Precision::None => {
                if !has_structure {
                    self.warning(loc, "empty declaration");
                }
                return;
            }
            Precision::High => "highp",
            Precision::Medium => "mediump",
            Precision::Low => "lowp",
        };
        if has_structure {
            self.error(loc, "precision qualifiers can't be applied to structures");
        } else {
            self.warning(
                loc,
                format_args!(
                    "empty declaration with precision qualifier, to set the default precision, \
                     use `precision {precision} {type_name};'"
                ),
            );
        }
    }

    #[doc(alias = "ast_declarator_list")]
    pub(crate) fn declarators(&mut self, to: List, list: &DeclaratorList) -> Option<Rvalue> {
        let loc = list.loc;
        let Some(full) = list
            .ty
            .as_ref()
            .filter(|_| !list.invariant && !list.precise)
        else {
            self.qualify_again(list);
            return None;
        };
        if let Some(specifier) = &full.specifier {
            self.type_specifier(specifier, Some(&full.qualifier));
        }
        let (ty, type_name) = self.full_type(full);
        if full.qualifier.has(Flags::BUFFER) && !ty.is_some_and(Type::is_interface) {
            self.error(
                loc,
                "buffer variables cannot be declared outside interface blocks",
            );
        }
        if ty.is_some_and(Type::contains_atomic) {
            self.check_atomic_qualifiers(&full.qualifier, loc);
        }
        if list.declarations.is_empty() {
            let name = type_name.unwrap_or("(null)");
            self.check_empty_declaration(loc, full, ty, name);
        }
        let mut result = None;
        for declaration in &list.declarations {
            let name = declaration.identifier;
            let Some(ty) = ty.filter(|ty| !ty.is_void()) else {
                let type_name = type_name.map_or(String::new(), |name| format!(" `{name}'"));
                self.error(
                    loc,
                    format_args!("invalid type{type_name} in declaration of `{name}'"),
                );
                continue;
            };
            self.declare(to, loc, full, ty, declaration, &mut result);
        }
        result
    }

    fn check_old_qualifiers(&mut self, qual: &Qualifier, name: &str, loc: Loc) {
        if qual.has(Flags::VARYING) && qual.has(Flags::IN | Flags::OUT) {
            let word = if qual.has(Flags::IN) { "in" } else { "out" };
            self.error(
                loc,
                format_args!(
                    "`varying {word}' qualifier in declaration of `{name}' only valid for \
                     geometry shaders using ARB_geometry_shader4 or EXT_geometry_shader4"
                ),
            );
        }
        if !self.state.is_version(130, 300)
            && !self.state.has_explicit_attrib_location()
            && !self.state.has_separate_shader_objects()
            && !self.state.has(ARB_fragment_coord_conventions)
        {
            for (flag, word) in [(Flags::OUT, "out"), (Flags::IN, "in")] {
                if qual.has(flag) {
                    let version = self.state.version();
                    self.error(
                        loc,
                        format_args!(
                            "`{word}' qualifier in declaration of `{name}' only valid for \
                             function parameters in {version}"
                        ),
                    );
                }
            }
        }
    }

    fn check_local_qualifiers(&mut self, qual: &Qualifier, name: &str, loc: Loc) {
        let (mode, extra) = if qual.has(Flags::ATTRIBUTE) {
            ("attribute", "")
        } else if qual.is_subroutine_decl() {
            ("subroutine uniform", "")
        } else if qual.has(Flags::UNIFORM) {
            ("uniform", "")
        } else if qual.has(Flags::VARYING) {
            ("varying", "")
        } else if qual.has(Flags::IN) {
            ("in", " or in function parameter list")
        } else if qual.has(Flags::OUT) {
            ("out", " or in function parameter list")
        } else {
            return;
        };
        self.error(
            loc,
            format_args!("{mode} variable `{name}' must be declared at global scope{extra}"),
        );
    }

    fn check_vertex_input(&mut self, ty: Type, loc: Loc) {
        use BaseType::*;
        let base = ty.without_array();
        let is_allowed = match base.base {
            Float | Uint64 | Int64 => true,
            Uint | Int => self.state.is_version(120, 300),
            Double => self.state.is_version(410, 0) || self.state.has(ARB_vertex_attrib_64bit),
            Sampler | Image => self.state.has_bindless(),
            _ => false,
        };
        if !is_allowed {
            let array = if ty.is_array() { "array of " } else { "" };
            self.error(
                loc,
                format_args!(
                    "vertex shader input / attribute cannot have type {array}`{}'",
                    base.name
                ),
            );
        } else if ty.is_array() {
            self.state.check_version(
                150,
                0,
                loc,
                "vertex shader input / attribute cannot have array type",
            );
        }
    }

    /// Structures between two stages must be flat in OpenGL ES.
    fn check_es_structure(&mut self, ty: Type, loc: Loc, what: &str) {
        if !ty.is_record() {
            return;
        }
        for member in ty.members() {
            if member.ty.is_array() || member.ty.is_record() {
                self.error(
                    loc,
                    format_args!("{what} cannot have a struct that contains an array or struct"),
                );
            }
        }
    }

    fn check_es_array_of_arrays(&mut self, ty: Type, loc: Loc) {
        if ty.is_array_of_arrays() {
            let stage = self.state.stage.name();
            self.error(
                loc,
                format_args!("{stage} shader output cannot have an array of arrays"),
            );
        }
    }

    fn check_es_fragment_input(&mut self, ty: Type, loc: Loc) {
        let base = ty.without_array();
        if base.is_boolean() || base.contains_opaque() {
            self.error(
                loc,
                format_args!("fragment shader input cannot have type {}", base.name),
            );
        }
        self.check_es_array_of_arrays(ty, loc);
        if ty.element().is_some_and(Type::is_record) {
            self.error(loc, "fragment shader input cannot have an array of structs");
        }
        self.check_es_structure(ty, loc, "fragment shader input");
    }

    fn check_input(&mut self, var: VarId, loc: Loc) {
        self.ir[var].data.read_only = true;
        let ty = self.ir[var].ty;
        match self.state.stage {
            Stage::Vertex => self.check_vertex_input(ty, loc),
            Stage::Geometry => {
                if !ty.is_array() {
                    self.error(loc, "geometry shader inputs must be arrays");
                }
                self.declare_geometry_input(loc, var);
            }
            Stage::Fragment if self.state.es_shader => self.check_es_fragment_input(ty, loc),
            Stage::TessCtrl | Stage::TessEval => self.declare_tess_input(loc, var),
            _ => {}
        }
    }

    fn check_output(&mut self, var: VarId, loc: Loc) {
        let stage = self.state.stage;
        let ty = self.ir[var].ty;
        if stage == Stage::Fragment {
            let base = ty.without_array();
            if base.is_record() || base.is_matrix() {
                self.error(
                    loc,
                    "fragment shader output cannot have struct or matrix type",
                );
            }
            if !matches!(base.base, BaseType::Uint | BaseType::Int | BaseType::Float) {
                self.error(
                    loc,
                    format_args!("fragment shader output cannot have type {}", base.name),
                );
            }
        }
        if self.state.es_shader {
            self.check_es_array_of_arrays(ty, loc);
            if stage <= Stage::Geometry {
                let is_per_vertex = stage == Stage::TessCtrl && !self.ir[var].data.patch;
                let ty = ty.element().filter(|_| is_per_vertex).unwrap_or(ty);
                let what = format!("{} shader output", stage.name());
                if ty.element().is_some_and(Type::is_record) {
                    self.error(loc, format_args!("{what} cannot have an array of structs"));
                }
                self.check_es_structure(ty, loc, &what);
            }
        }
        if stage == Stage::TessCtrl {
            self.declare_tess_ctrl_output(loc, var);
        }
    }

    /// Declares one variable of a list. `result` gets the value of its initializer.
    fn declare(
        &mut self,
        to: List,
        loc: Loc,
        full: &FullType,
        ty: Type,
        declaration: &Declaration,
        result: &mut Option<Rvalue>,
    ) {
        let qual = &full.qualifier;
        let stage = self.state.stage;
        let name = declaration.identifier;
        let mut identifier = name;
        if qual.is_subroutine_decl() {
            let type_name = full.specifier.as_ref().and_then(|specifier| specifier.name);
            if type_name.and_then(|name| self.symbols.ty(name)).is_none() {
                self.error(loc, format_args!("invalid type in declaration of `{name}'"));
            }
            identifier = intern(&self.subroutine_uniform_name(name));
        }
        let ty = self.array_type(loc, ty, declaration.array.as_deref());
        let var = self.ir.new_var(ty, identifier, VarMode::Auto);
        self.check_old_qualifiers(qual, name, loc);
        self.apply_type_qualifier(qual, var, loc, false);
        self.apply_layout_qualifier(qual, var, loc);
        if qual.has(Flags::INVARIANT) && !self.is_allowed_invariant(var) {
            self.error(
                loc,
                format_args!(
                    "`{identifier}' cannot be marked invariant; interfaces between shader stages \
                     only"
                ),
            );
        }
        if self.current_function.is_some() {
            self.check_local_qualifiers(qual, identifier, loc);
        } else {
            match self.ir[var].data.mode {
                VarMode::ShaderIn => self.check_input(var, loc),
                VarMode::ShaderOut => self.check_output(var, loc),
                _ if self.ir[var].ty.contains_subroutine() => {
                    self.ir[var].data.how_declared = Declared::Hidden;
                }
                _ => {}
            }
        }
        if stage != Stage::TessEval && qual.has(Flags::PATCH) && qual.has(Flags::IN) {
            self.error(
                loc,
                "'patch in' can only be used in a tessellation evaluation shader",
            );
        }
        if stage != Stage::TessCtrl && qual.has(Flags::PATCH) && qual.has(Flags::OUT) {
            self.error(
                loc,
                "'patch out' can only be used in a tessellation control shader",
            );
        }
        if qual.precision != Precision::None {
            self.state.check_precision_qualifiers_allowed(loc);
            if !precision_qualifier_allowed(self.ir[var].ty) {
                self.error(
                    loc,
                    "precision qualifiers apply only to floating point, integer and opaque types",
                );
            }
        }
        let has_bindless = self.state.has_bindless();
        if !qual.has(Flags::UNIFORM)
            && (ty.contains_atomic() || !has_bindless && ty.contains_opaque())
        {
            let kind = if has_bindless { "atomic" } else { "opaque" };
            self.error(
                loc,
                format_args!("{kind} variables must be declared uniform"),
            );
        }

        let (var, is_redeclaration) = self.redeclared(var, declaration.loc, false);
        if is_redeclaration {
            let data = &mut self.ir[var].data;
            let was_in_block = data.how_declared == Declared::InBlock;
            data.how_declared = Declared::Normally;
            if identifier.starts_with("gl_") && was_in_block {
                self.error(
                    loc,
                    format_args!("`{identifier}' has already been redeclared using gl_PerVertex"),
                );
            }
        }
        let instructions = self.ir.new_list();
        if let Some(initializer) = &declaration.initializer {
            *result = self.initialize(instructions, var, name, initializer, full);
        } else {
            self.validate_array_dimensions(ty, loc);
            if qual.has(Flags::CONSTANT) {
                self.error(
                    loc,
                    format_args!("const declaration of `{name}' must be initialized"),
                );
            }
        }
        let ty = self.ir[var].ty;
        if self.state.es_shader && ty.is_unsized_array() {
            let is_implicitly_sized = match self.ir[var].data.mode {
                VarMode::ShaderIn => (Stage::TessCtrl..=Stage::Geometry).contains(&stage),
                VarMode::ShaderOut => stage == Stage::TessCtrl,
                _ => false,
            };
            if !is_implicitly_sized {
                self.error(loc, "unsized array declarations are not allowed in GLSL ES");
            }
        }
        if ty.is_unsized_array() && ty.without_array().is_atomic_uint() {
            self.error(loc, "Unsized array of atomic_uint is not allowed");
        }
        if !is_redeclaration {
            self.validate_identifier(name, loc);
            if !self.symbols.add_variable(identifier, var) {
                self.error(
                    loc,
                    format_args!("name `{name}' already taken in the current scope"),
                );
                return;
            }
            let node = self.ir.new_node(uam_ir::Inst::Variable(var));
            self.ir.push_head(to, node);
        }
        self.ir.append_list(to, instructions);
    }
}
