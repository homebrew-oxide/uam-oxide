// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

//! Joins and checks the qualifiers of declarations.

use std::mem::take;
use std::rc::Rc;

use uam_ast::*;
use uam_types::context::MAX_TRANSFORM_FEEDBACK_BUFFERS;
use uam_types::{Precision, Stage, gl};

use super::{Parser, constant};
use crate::lr::Abort;

const MATRIX_LAYOUTS: Flags = Flags(Flags::ROW_MAJOR.0 | Flags::COLUMN_MAJOR.0);
const BLOCK_LAYOUTS: Flags =
    Flags(Flags::STD140.0 | Flags::PACKED.0 | Flags::SHARED.0 | Flags::STD430.0);

/// Where two sets of qualifiers come from. It decides what may be there twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// The same `layout()`.
    OneLayout,
    /// Several `layout()` of one declaration.
    Layouts,
    Declarations,
}

impl Merge {
    pub fn layouts_if(repeated: bool) -> Self {
        if repeated {
            Self::Layouts
        } else {
            Self::Declarations
        }
    }
}

pub fn flag(flags: Flags) -> Box<Qualifier> {
    Box::new(Qualifier {
        flags,
        ..Qualifier::default()
    })
}

pub fn subroutines(declarations: Vec<Declaration>) -> Box<Qualifier> {
    let mut qualifier = flag(Flags::SUBROUTINE);
    qualifier.subroutine_list = Some(Rc::new(SubroutineList {
        loc: Loc::default(),
        declarations,
    }));
    qualifier
}

/// An output without a stream or buffer of its own uses the one that was set last.
pub fn set_out_defaults(state: &State, out: &mut Qualifier) {
    if state.stage == Stage::Geometry && state.has_explicit_attrib_stream() {
        out.flags |= Flags::STREAM;
        out.flags.set(Flags::EXPLICIT_STREAM, false);
        out.stream = state.out_qualifier.stream.clone();
    }
    if state.has_enhanced_layouts() {
        out.flags |= Flags::XFB_BUFFER;
        out.flags.set(Flags::EXPLICIT_XFB_BUFFER, false);
        out.xfb_buffer = state.out_qualifier.xfb_buffer.clone();
    }
}

/// Adds the values of `new` to those of an earlier declaration, or replaces them.
fn merge_values(
    old: &mut Option<Rc<LayoutExpr>>,
    new: &Option<Rc<LayoutExpr>>,
    was_set: bool,
    how: Merge,
) {
    match (old, new) {
        (Some(old), Some(new)) if was_set && how == Merge::Declarations => old.merge(new),
        (old, new) => *old = new.clone(),
    }
}

impl Parser<'_> {
    /// Checks that a key of the default qualifiers does not change its value.
    fn check_same<T: PartialEq>(
        &mut self,
        loc: Loc,
        old: Option<T>,
        new: Option<T>,
        what: &str,
    ) -> bool {
        let same = old.is_none() || new.is_none() || old == new;
        if !same {
            self.state
                .error(loc, format_args!("conflicting {what} specified"));
        }
        same
    }

    #[doc(alias = "validate_prim_type")]
    #[doc(alias = "validate_vertex_spacing")]
    #[doc(alias = "validate_ordering")]
    fn check_conflicts(&mut self, loc: Loc, old: &Conflicting, new: &Conflicting) -> bool {
        let prim_type = if self.state.stage == Stage::Geometry {
            "input primitive type"
        } else {
            "input primitive mode"
        };
        let mut good = self.check_same(loc, old.prim_type, new.prim_type, prim_type);
        good &= self.check_same(loc, old.spacing, new.spacing, "vertex spacing");
        good &= self.check_same(loc, old.ordering, new.ordering, "ordering");
        good
    }

    /// Adds the qualifiers `q` to `this`.
    #[doc(alias = "merge_qualifier")]
    pub fn merge(
        &mut self,
        loc: Loc,
        this: &mut Qualifier,
        q: &Qualifier,
        how: Merge,
    ) -> Result<(), Abort> {
        let mut allowed_twice =
            MATRIX_LAYOUTS | BLOCK_LAYOUTS | Flags::EXPLICIT_BINDING | Flags::EXPLICIT_OFFSET;
        if self.state.stage == Stage::Geometry {
            allowed_twice |= Flags::STREAM;
        }
        let twice = this.flags & q.flags & !allowed_twice;
        if how == Merge::OneLayout && !self.state.has_enhanced_layouts() && !twice.is_empty() {
            return self.fail(loc, "duplicate layout qualifiers used");
        }
        if how == Merge::Layouts && !self.state.has_420pack_or_es31() {
            return self.fail(loc, "duplicate layout(...) qualifiers");
        }

        // These errors do not keep the rest from being joined.
        let good = self.check_conflicts(loc, &Conflicting::of(this), &Conflicting::of(q));
        if q.has(Flags::PRIM_TYPE) {
            this.prim_type = q.prim_type;
        }
        if q.has(Flags::VERTEX_SPACING) {
            this.vertex_spacing = q.vertex_spacing;
        }
        if q.has(Flags::ORDERING) {
            this.ordering = q.ordering;
        }
        if q.has(Flags::POINT_MODE) {
            this.point_mode = q.point_mode;
        }
        let had = this.flags;
        if q.has(Flags::MAX_VERTICES) {
            let was_set = had.has(Flags::MAX_VERTICES);
            merge_values(&mut this.max_vertices, &q.max_vertices, was_set, how);
        }
        if q.has(Flags::INVOCATIONS) {
            let was_set = had.has(Flags::INVOCATIONS);
            merge_values(&mut this.invocations, &q.invocations, was_set, how);
        }
        if q.has(Flags::VERTICES) {
            let was_set = had.has(Flags::VERTICES);
            merge_values(&mut this.vertices, &q.vertices, was_set, how);
        }
        let sizes = [
            Flags::LOCAL_SIZE_X,
            Flags::LOCAL_SIZE_Y,
            Flags::LOCAL_SIZE_Z,
        ];
        for (i, size) in sizes.into_iter().enumerate() {
            if q.has(size) {
                merge_values(&mut this.local_size[i], &q.local_size[i], true, how);
            }
        }
        if q.subroutine_list.is_some() {
            if this.subroutine_list.is_some() {
                let message = "conflicting subroutine qualifiers used";
                self.state.error(loc, message);
            } else {
                this.subroutine_list = q.subroutine_list.clone();
            }
        }
        self.merge_outputs(this, q);

        if q.has(MATRIX_LAYOUTS) {
            this.flags.set(MATRIX_LAYOUTS, false);
        }
        if q.has(BLOCK_LAYOUTS) {
            this.flags.set(BLOCK_LAYOUTS, false);
        }
        this.flags |= q.flags;
        if this.has(Flags::IN) && !(this.flags & !self.input_flags()).is_empty() {
            return self.fail(loc, "invalid input layout qualifier used");
        }

        for (flags, old, new) in [
            (Flags::EXPLICIT_ALIGN, &mut this.align, &q.align),
            (Flags::EXPLICIT_LOCATION, &mut this.location, &q.location),
            (Flags::EXPLICIT_INDEX, &mut this.index, &q.index),
            (Flags::EXPLICIT_COMPONENT, &mut this.component, &q.component),
            (Flags::EXPLICIT_BINDING, &mut this.binding, &q.binding),
            (
                Flags::EXPLICIT_OFFSET | Flags::EXPLICIT_XFB_OFFSET,
                &mut this.offset,
                &q.offset,
            ),
        ] {
            if q.has(flags) {
                *old = new.clone();
            }
        }
        if q.precision != Precision::None {
            this.precision = q.precision;
        }
        if q.has(Flags::EXPLICIT_IMAGE_FORMAT) {
            this.image_format = q.image_format;
            this.image_base_type = q.image_base_type;
        }
        if good { Ok(()) } else { Err(Abort) }
    }

    fn merge_outputs(&self, this: &mut Qualifier, q: &Qualifier) {
        let state = &self.state;
        let is_output = this.has(Flags::OUT) && !this.has(Flags::IN);
        if state.stage == Stage::Geometry
            && state.has_explicit_attrib_stream()
            && !this.has(Flags::EXPLICIT_STREAM)
        {
            if q.has(Flags::STREAM) {
                this.flags |= Flags::STREAM;
                this.stream = q.stream.clone();
            } else if !this.has(Flags::STREAM) && is_output {
                this.flags |= Flags::STREAM;
                this.stream = state.out_qualifier.stream.clone();
            }
        }
        if !state.has_enhanced_layouts() {
            return;
        }
        if !this.has(Flags::EXPLICIT_XFB_BUFFER) {
            if q.has(Flags::XFB_BUFFER) {
                this.flags |= Flags::XFB_BUFFER;
                this.xfb_buffer = q.xfb_buffer.clone();
            } else if !this.has(Flags::XFB_BUFFER) && is_output {
                this.flags |= Flags::XFB_BUFFER;
                this.xfb_buffer = state.out_qualifier.xfb_buffer.clone();
            }
        }
        if q.has(Flags::EXPLICIT_XFB_STRIDE) {
            this.flags |= Flags::XFB_STRIDE | Flags::EXPLICIT_XFB_STRIDE;
            this.xfb_stride = q.xfb_stride.clone();
        }
    }

    /// What an input or a parameter of a function can have.
    fn input_flags(&self) -> Flags {
        let flags = Flags::CENTROID
            | Flags::CONSTANT
            | Flags::EXPLICIT_COMPONENT
            | Flags::EXPLICIT_LOCATION
            | Flags::FLAT
            | Flags::IN
            | Flags::INVARIANT
            | Flags::NOPERSPECTIVE
            | Flags::ORIGIN_UPPER_LEFT
            | Flags::OUT
            | Flags::PATCH
            | Flags::PIXEL_CENTER_INTEGER
            | Flags::PRECISE
            | Flags::SAMPLE
            | Flags::SMOOTH
            | Flags::NON_COHERENT;
        if !self.state.has_bindless() {
            return flags;
        }
        flags
            | Flags::COHERENT
            | Flags::VOLATILE
            | Flags::RESTRICT
            | Flags::READ_ONLY
            | Flags::WRITE_ONLY
            | Flags::EXPLICIT_IMAGE_FORMAT
    }

    /// Joins the qualifiers in front of a declaration. The error is in the state.
    pub fn merged(
        &mut self,
        loc: Loc,
        mut first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        let _ = self.merge(loc, &mut first, &rest, Merge::Declarations);
        first
    }

    pub fn single_qualifier(
        &mut self,
        loc: Loc,
        mut rest: Box<Qualifier>,
        flag: Flags,
        message: &str,
    ) -> Box<Qualifier> {
        if rest.has(flag) {
            self.state.error(loc, message);
        }
        rest.flags |= flag;
        rest
    }

    /// Before GLSL 4.20 the qualifiers have a fixed order.
    fn check_order(&mut self, loc: Loc, is_wrong: bool, message: &str) {
        if is_wrong && !self.state.has_420pack_or_es31() {
            self.state.error(loc, message);
        }
    }

    pub fn invariant(&mut self, loc: Loc, rest: Box<Qualifier>) -> Box<Qualifier> {
        let is_precise = rest.has(Flags::PRECISE);
        let message = "duplicate \"invariant\" qualifier";
        let all = self.single_qualifier(loc, rest, Flags::INVARIANT, message);
        let message = "\"invariant\" must come after \"precise\"";
        self.check_order(loc, is_precise, message);
        if self.state.is_version(430, 300) && all.has(Flags::IN) {
            let message = "invariant qualifiers cannot be used with shader inputs";
            self.state.error(loc, message);
        }
        all
    }

    pub fn interpolation(
        &mut self,
        loc: Loc,
        first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if rest.has_interpolation() {
            self.state.error(loc, "duplicate interpolation qualifier");
        }
        let message = "interpolation qualifiers must come after \"precise\" or \"invariant\"";
        self.check_order(loc, rest.has(Flags::PRECISE | Flags::INVARIANT), message);
        self.merged(loc, first, rest)
    }

    pub fn layout(
        &mut self,
        loc: Loc,
        mut first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        let how = Merge::layouts_if(rest.has_layout());
        // The error is in the state.
        let _ = self.merge(loc, &mut first, &rest, how);
        first
    }

    pub fn auxiliary_storage(
        &mut self,
        loc: Loc,
        first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if rest.has_auxiliary_storage() {
            let message = "duplicate auxiliary storage qualifier (centroid or sample)";
            self.state.error(loc, message);
        }
        let is_wrong = rest.has(Flags::PRECISE | Flags::INVARIANT)
            || rest.has_interpolation()
            || rest.has_layout();
        let message = "auxiliary storage qualifiers must come just before storage qualifiers";
        self.check_order(loc, is_wrong, message);
        self.merged(loc, first, rest)
    }

    pub fn storage(
        &mut self,
        loc: Loc,
        first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if rest.has_storage() {
            self.state.error(loc, "duplicate storage qualifier");
        }
        let is_wrong = rest.has(Flags::PRECISE | Flags::INVARIANT)
            || rest.has_interpolation()
            || rest.has_layout()
            || rest.has_auxiliary_storage();
        let message = "storage qualifiers must come after precise, invariant, interpolation, \
                       layout and auxiliary storage qualifiers";
        self.check_order(loc, is_wrong, message);
        self.merged(loc, first, rest)
    }

    pub fn precision(
        &mut self,
        loc: Loc,
        precision: Precision,
        mut rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if rest.precision != Precision::None {
            self.state.error(loc, "duplicate precision qualifier");
        }
        let is_wrong = !rest.flags.is_empty();
        self.check_order(loc, is_wrong, "precision qualifiers must come last");
        rest.precision = precision;
        rest
    }

    pub fn parameter_direction(
        &mut self,
        loc: Loc,
        first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if rest.has(Flags::IN | Flags::OUT) {
            self.state.error(loc, "duplicate in/out/inout qualifier");
        }
        let message = "in/out/inout must come after const or precise";
        self.check_order(loc, rest.has(Flags::CONSTANT), message);
        self.merged(loc, first, rest)
    }

    pub fn out(&self) -> Box<Qualifier> {
        let mut out = flag(Flags::OUT);
        set_out_defaults(&self.state, &mut out);
        out
    }

    pub fn inout(&mut self, loc: Loc) -> Box<Qualifier> {
        if !self.state.has_framebuffer_fetch()
            || !self.state.is_version(130, 300)
            || self.state.stage != Stage::Fragment
        {
            let message = "A single interface variable cannot be declared as both input and output";
            self.state.error(loc, message);
        }
        flag(Flags::IN | Flags::OUT)
    }

    pub fn patch_block(
        &mut self,
        loc: Loc,
        first: Box<Qualifier>,
        mut rest: Box<Qualifier>,
    ) -> Box<Qualifier> {
        if !first.has(Flags::PATCH) {
            self.state.error(loc, "invalid interface qualifier");
        }
        if rest.has_auxiliary_storage() {
            self.state.error(loc, "duplicate patch qualifier");
        }
        rest.flags |= Flags::PATCH;
        rest
    }

    pub fn layout_list(
        &mut self,
        loc: Loc,
        mut list: Box<Qualifier>,
        next: Box<Qualifier>,
    ) -> Result<Box<Qualifier>, Abort> {
        self.merge(loc, &mut list, &next, Merge::OneLayout)?;
        Ok(list)
    }

    /// Joins the `layout()` of a statement such as `layout(...) layout(...) in;`.
    pub fn layout_defaults(
        &mut self,
        loc: Loc,
        mut first: Box<Qualifier>,
        rest: Box<Qualifier>,
    ) -> Result<Box<Qualifier>, Abort> {
        self.merge(loc, &mut first, &rest, Merge::Layouts)?;
        Ok(first)
    }

    #[doc(alias = "validate_in_qualifier")]
    pub fn check_in(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<Box<Qualifier>, Abort> {
        let stage = self.state.stage;
        let (primitives, allowed): (&[u32], Flags) = match stage {
            Stage::TessEval => (
                &[gl::TRIANGLES, gl::QUADS, gl::ISOLINES],
                Flags::PRIM_TYPE | Flags::VERTEX_SPACING | Flags::ORDERING | Flags::POINT_MODE,
            ),
            Stage::Geometry => (
                &[
                    gl::POINTS,
                    gl::LINES,
                    gl::LINES_ADJACENCY,
                    gl::TRIANGLES,
                    gl::TRIANGLES_ADJACENCY,
                ],
                Flags::PRIM_TYPE | Flags::INVOCATIONS,
            ),
            Stage::Fragment => (
                &[],
                Flags::EARLY_FRAGMENT_TESTS
                    | Flags::INNER_COVERAGE
                    | Flags::POST_DEPTH_COVERAGE
                    | Flags::PIXEL_INTERLOCK_ORDERED
                    | Flags::PIXEL_INTERLOCK_UNORDERED
                    | Flags::SAMPLE_INTERLOCK_ORDERED
                    | Flags::SAMPLE_INTERLOCK_UNORDERED,
            ),
            Stage::Compute => (&[], Flags::LOCAL_SIZE | Flags::LOCAL_SIZE_VARIABLE),
            Stage::Vertex | Stage::TessCtrl => (&[], Flags::NONE),
        };
        let mut good = true;
        let is_bad_primitive = q.has(Flags::PRIM_TYPE) && !primitives.contains(&q.prim_type);
        let problem = match stage {
            Stage::Geometry if is_bad_primitive => {
                Some("invalid geometry shader input primitive type")
            }
            Stage::TessEval if is_bad_primitive => {
                Some("invalid tessellation evaluation shader input primitive type")
            }
            Stage::Vertex | Stage::TessCtrl => Some(
                "input layout qualifiers only valid in geometry, tessellation, fragment and \
                 compute shaders",
            ),
            _ => None,
        };
        if let Some(problem) = problem {
            good = false;
            self.state.error(loc, problem);
        }
        if !(q.flags & !allowed).is_empty() {
            good = false;
            self.state
                .error(loc, "invalid input layout qualifiers used");
        }
        // The merge checks this too, but here the location is closer.
        let old = Conflicting::of(&self.state.in_qualifier);
        good &= self.check_conflicts(loc, &old, &Conflicting::of(&q));
        if good { Ok(q) } else { Err(Abort) }
    }

    #[doc(alias = "validate_out_qualifier")]
    pub fn check_out(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<Box<Qualifier>, Abort> {
        let feedback = Flags::EXPLICIT_XFB_BUFFER
            | Flags::XFB_BUFFER
            | Flags::EXPLICIT_XFB_STRIDE
            | Flags::XFB_STRIDE;
        let mut good = true;
        let allowed = match self.state.stage {
            Stage::Geometry => {
                let primitives = [gl::POINTS, gl::LINE_STRIP, gl::TRIANGLE_STRIP];
                if q.has(Flags::PRIM_TYPE) && !primitives.contains(&q.prim_type) {
                    good = false;
                    let message = "invalid geometry shader output primitive type";
                    self.state.error(loc, message);
                }
                feedback
                    | Flags::STREAM
                    | Flags::EXPLICIT_STREAM
                    | Flags::MAX_VERTICES
                    | Flags::PRIM_TYPE
            }
            Stage::TessCtrl => feedback | Flags::VERTICES,
            Stage::TessEval | Stage::Vertex => feedback,
            Stage::Fragment => Flags::BLEND_SUPPORT,
            Stage::Compute => {
                good = false;
                let message = "out layout qualifiers only valid in geometry, tessellation, vertex \
                               and fragment shaders";
                self.state.error(loc, message);
                Flags::NONE
            }
        };
        if !(q.flags & !allowed).is_empty() {
            good = false;
            self.state
                .error(loc, "invalid output layout qualifiers used");
        }
        if good { Ok(q) } else { Err(Abort) }
    }

    #[doc(alias = "merge_bindless_qualifier")]
    pub fn default_uniform(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<(), Abort> {
        let mut default = take(&mut self.state.default_uniform_qualifier);
        let merged = self.merge(loc, &mut default, &q, Merge::Declarations);
        let state = &mut self.state;
        for (flag, specified) in [
            (
                Flags::BINDLESS_SAMPLER,
                &mut state.bindless_sampler_specified,
            ),
            (Flags::BINDLESS_IMAGE, &mut state.bindless_image_specified),
            (Flags::BOUND_SAMPLER, &mut state.bound_sampler_specified),
            (Flags::BOUND_IMAGE, &mut state.bound_image_specified),
        ] {
            *specified |= default.has(flag);
            default.flags.set(flag, false);
        }
        if merged.is_ok() {
            self.push_to_global(loc, &mut default);
        }
        self.state.default_uniform_qualifier = default;
        merged
    }

    pub fn default_buffer(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<(), Abort> {
        let mut default = take(&mut self.state.default_shader_storage_qualifier);
        let merged = self.merge(loc, &mut default, &q, Merge::Declarations);
        if merged.is_ok() {
            self.push_to_global(loc, &mut default);
            if default.has(Flags::EXPLICIT_BINDING) {
                let message = "binding qualifier cannot be set for default layout";
                self.state.error(loc, message);
            }
        }
        self.state.default_shader_storage_qualifier = default;
        merged
    }

    #[doc(alias = "merge_into_in_qualifier")]
    pub fn default_in(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<Option<Box<Node>>, Abort> {
        let mut node = None;
        let mut all = take(&mut self.state.in_qualifier);
        if self.state.stage == Stage::Geometry
            && q.has(Flags::PRIM_TYPE)
            && !all.has(Flags::PRIM_TYPE)
        {
            node = Some(Box::new(Node::GsInputLayout(loc, q.prim_type)));
        }
        let mut merged = self.merge(loc, &mut all, &q, Merge::Declarations);

        let state = &mut self.state;
        for (flag, specified) in [
            (
                Flags::EARLY_FRAGMENT_TESTS,
                &mut state.fs_early_fragment_tests,
            ),
            (Flags::INNER_COVERAGE, &mut state.fs_inner_coverage),
            (
                Flags::POST_DEPTH_COVERAGE,
                &mut state.fs_post_depth_coverage,
            ),
            (
                Flags::PIXEL_INTERLOCK_ORDERED,
                &mut state.fs_pixel_interlock_ordered,
            ),
            (
                Flags::PIXEL_INTERLOCK_UNORDERED,
                &mut state.fs_pixel_interlock_unordered,
            ),
            (
                Flags::SAMPLE_INTERLOCK_ORDERED,
                &mut state.fs_sample_interlock_ordered,
            ),
            (
                Flags::SAMPLE_INTERLOCK_UNORDERED,
                &mut state.fs_sample_interlock_unordered,
            ),
            (
                Flags::LOCAL_SIZE_VARIABLE,
                &mut state.cs_input_local_size_variable_specified,
            ),
        ] {
            *specified |= all.has(flag);
            all.flags.set(flag, false);
        }
        if state.fs_inner_coverage && state.fs_post_depth_coverage {
            let message = "inner_coverage & post_depth_coverage layout qualifiers are mutually \
                           exclusives";
            state.error(loc, message);
            merged = Err(Abort);
        }
        let interlocks = [
            state.fs_pixel_interlock_ordered,
            state.fs_pixel_interlock_unordered,
            state.fs_sample_interlock_ordered,
            state.fs_sample_interlock_unordered,
        ];
        if interlocks.into_iter().filter(|on| *on).count() > 1 {
            let message = "only one interlock mode can be used at any time.";
            state.error(loc, message);
            merged = Err(Abort);
        }
        if all.has(Flags::LOCAL_SIZE) {
            let size = take(&mut all.local_size);
            node = Some(Box::new(Node::CsInputLayout(loc, size)));
            all.flags.set(Flags::LOCAL_SIZE, false);
        }
        if merged.is_ok() {
            self.push_to_global(loc, &mut all);
        }
        self.state.in_qualifier = all;
        merged.map(|()| node)
    }

    #[doc(alias = "merge_into_out_qualifier")]
    pub fn default_out(&mut self, loc: Loc, q: Box<Qualifier>) -> Result<Option<Box<Node>>, Abort> {
        let mut all = take(&mut self.state.out_qualifier);
        let merged = self.merge(loc, &mut all, &q, Merge::Declarations);
        // The next statement can change these.
        all.flags.set(
            Flags::EXPLICIT_XFB_BUFFER | Flags::EXPLICIT_XFB_STRIDE,
            false,
        );
        if self.state.stage == Stage::Geometry {
            all.flags.set(Flags::EXPLICIT_STREAM, false);
        }
        self.state.out_qualifier = all;
        merged?;

        let mut all = self.state.out_qualifier.clone();
        self.push_to_global(loc, &mut all);
        self.state.out_qualifier.flags = all.flags;
        let is_tess_ctrl = self.state.stage == Stage::TessCtrl;
        Ok(is_tess_ctrl.then(|| Box::new(Node::TcsOutputLayout(loc))))
    }

    /// The stride of a transform feedback buffer counts for the whole shader.
    pub fn push_to_global(&mut self, loc: Loc, q: &mut Qualifier) {
        if !q.has(Flags::XFB_STRIDE) {
            return;
        }
        q.flags.set(Flags::XFB_STRIDE, false);
        let Some(buffer) = self.feedback_buffer(loc, q.xfb_buffer.as_deref()) else {
            return;
        };
        let stride = LayoutExpr {
            loc,
            values: q.xfb_stride.iter().cloned().collect::<Vec<_>>().into(),
        };
        match &mut self.state.out_qualifier.out_xfb_stride[buffer] {
            Some(old) => old.merge(&stride),
            none => *none = Some(Rc::new(stride)),
        }
    }

    #[doc(alias = "process_qualifier_constant")]
    fn feedback_buffer(&mut self, loc: Loc, buffer: Option<&Expr>) -> Option<usize> {
        let Some(buffer) = buffer else {
            return Some(0);
        };
        let Some(number) = constant::evaluate(buffer) else {
            let message = "xfb_buffer must be an integral constant expression";
            self.state.error(loc, message);
            return None;
        };
        if number < 0 {
            let message = format_args!("xfb_buffer layout qualifier is invalid ({number} < 0)");
            self.state.error(loc, message);
            return None;
        }
        if number as u32 >= MAX_TRANSFORM_FEEDBACK_BUFFERS {
            let message = format_args!(
                "invalid xfb_buffer specified {number} is larger than \
                 MAX_TRANSFORM_FEEDBACK_BUFFERS - 1 ({}).",
                MAX_TRANSFORM_FEEDBACK_BUFFERS - 1
            );
            self.state.error(loc, message);
            return None;
        }
        Some(number as usize)
    }
}

/// What has to be the same in all declarations of a shader.
struct Conflicting {
    prim_type: Option<u32>,
    spacing: Option<uam_types::TessSpacing>,
    ordering: Option<u32>,
}

impl Conflicting {
    fn of(q: &Qualifier) -> Self {
        Self {
            prim_type: q.has(Flags::PRIM_TYPE).then_some(q.prim_type),
            spacing: q.has(Flags::VERTEX_SPACING).then_some(q.vertex_spacing),
            ordering: q.has(Flags::ORDERING).then_some(q.ordering),
        }
    }
}
