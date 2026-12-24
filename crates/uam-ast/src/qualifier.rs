// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

use std::fmt;
use std::ops::{BitAnd, BitOr, BitOrAssign, Not};
use std::rc::Rc;

use uam_types::{BaseType, DepthLayout, Precision, TessSpacing};

use crate::{Expr, LayoutExpr, SubroutineList};

/// The set of qualifiers that a declaration has.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags(pub u128);

macro_rules! flags {
    ($($name:ident = $text:literal),* $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Bit { $($name),* }

        impl Flags {
            $(pub const $name: Self = Self(1 << Bit::$name as u32);)*

            /// All flags with their names.
            pub const NAMES: &'static [(Self, &'static str)] = &[$((Self::$name, $text)),*];
        }
    };
}

flags! {
    INVARIANT = "invariant",
    PRECISE = "precise",
    CONSTANT = "constant",
    ATTRIBUTE = "attribute",
    VARYING = "varying",
    IN = "in",
    OUT = "out",
    CENTROID = "centroid",
    SAMPLE = "sample",
    PATCH = "patch",
    UNIFORM = "uniform",
    BUFFER = "buffer",
    SHARED_STORAGE = "shared_storage",
    SMOOTH = "smooth",
    FLAT = "flat",
    NOPERSPECTIVE = "noperspective",
    ORIGIN_UPPER_LEFT = "origin_upper_left",
    PIXEL_CENTER_INTEGER = "pixel_center_integer",
    EXPLICIT_ALIGN = "explicit_align",
    EXPLICIT_LOCATION = "explicit_location",
    EXPLICIT_INDEX = "explicit_index",
    EXPLICIT_COMPONENT = "explicit_component",
    EXPLICIT_BINDING = "explicit_binding",
    EXPLICIT_OFFSET = "explicit_offset",
    DEPTH_TYPE = "depth_type",
    STD140 = "std140",
    STD430 = "std430",
    SHARED = "shared",
    PACKED = "packed",
    COLUMN_MAJOR = "column_major",
    ROW_MAJOR = "row_major",
    PRIM_TYPE = "prim_type",
    MAX_VERTICES = "max_vertices",
    LOCAL_SIZE_X = "local_size_x",
    LOCAL_SIZE_Y = "local_size_y",
    LOCAL_SIZE_Z = "local_size_z",
    LOCAL_SIZE_VARIABLE = "local_size_variable",
    EARLY_FRAGMENT_TESTS = "early_fragment_tests",
    EXPLICIT_IMAGE_FORMAT = "explicit_image_format",
    COHERENT = "coherent",
    VOLATILE = "volatile",
    RESTRICT = "restrict",
    READ_ONLY = "read_only",
    WRITE_ONLY = "write_only",
    INVOCATIONS = "invocations",
    STREAM = "stream",
    EXPLICIT_STREAM = "explicit_stream",
    EXPLICIT_XFB_OFFSET = "explicit_xfb_offset",
    XFB_BUFFER = "xfb_buffer",
    EXPLICIT_XFB_BUFFER = "explicit_xfb_buffer",
    XFB_STRIDE = "xfb_stride",
    EXPLICIT_XFB_STRIDE = "explicit_xfb_stride",
    VERTEX_SPACING = "vertex_spacing",
    ORDERING = "ordering",
    POINT_MODE = "point_mode",
    VERTICES = "vertices",
    SUBROUTINE = "subroutine",
    BLEND_SUPPORT = "blend_support",
    POST_DEPTH_COVERAGE = "post_depth_coverage",
    PIXEL_INTERLOCK_ORDERED = "pixel_interlock_ordered",
    PIXEL_INTERLOCK_UNORDERED = "pixel_interlock_unordered",
    SAMPLE_INTERLOCK_ORDERED = "sample_interlock_ordered",
    SAMPLE_INTERLOCK_UNORDERED = "sample_interlock_unordered",
    INNER_COVERAGE = "inner_coverage",
    BINDLESS_SAMPLER = "bindless_sampler",
    BINDLESS_IMAGE = "bindless_image",
    BOUND_SAMPLER = "bound_sampler",
    BOUND_IMAGE = "bound_image",
    NON_COHERENT = "non_coherent",
    VIEWPORT_RELATIVE = "viewport_relative",
}

impl Flags {
    pub const NONE: Self = Self(0);
    pub const LOCAL_SIZE: Self =
        Self(Self::LOCAL_SIZE_X.0 | Self::LOCAL_SIZE_Y.0 | Self::LOCAL_SIZE_Z.0);

    /// Whether one of `flags` is set.
    pub fn has(self, flags: Self) -> bool {
        self.0 & flags.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn set(&mut self, flags: Self, on: bool) {
        self.0 = self.0 & !flags.0 | if on { flags.0 } else { 0 };
    }
}

impl BitOr for Flags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for Flags {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

impl BitAnd for Flags {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl Not for Flags {
    type Output = Self;

    fn not(self) -> Self {
        Self(!self.0)
    }
}

impl fmt::Debug for Flags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = Self::NAMES.iter().filter(|(flag, _)| self.has(*flag));
        f.debug_set().entries(names.map(|(_, name)| name)).finish()
    }
}

/// All qualifiers of a declaration. A copy shares the expressions.
#[doc(alias = "ast_type_qualifier")]
#[derive(Clone, Debug)]
pub struct Qualifier {
    pub flags: Flags,
    pub precision: Precision,
    pub depth_type: DepthLayout,
    pub align: Option<Rc<Expr>>,
    pub invocations: Option<Rc<LayoutExpr>>,
    pub location: Option<Rc<Expr>>,
    pub index: Option<Rc<Expr>>,
    pub component: Option<Rc<Expr>>,
    pub max_vertices: Option<Rc<LayoutExpr>>,
    pub stream: Option<Rc<Expr>>,
    pub xfb_buffer: Option<Rc<Expr>>,
    pub xfb_stride: Option<Rc<Expr>>,
    pub out_xfb_stride: [Option<Rc<LayoutExpr>>; 4],
    /// OpenGL number of the primitive.
    pub prim_type: u32,
    pub binding: Option<Rc<Expr>>,
    pub offset: Option<Rc<Expr>>,
    pub local_size: [Option<Rc<LayoutExpr>>; 3],
    pub vertex_spacing: TessSpacing,
    /// OpenGL number of the order of vertices.
    pub ordering: u32,
    pub point_mode: bool,
    pub vertices: Option<Rc<LayoutExpr>>,
    /// OpenGL number of the format.
    pub image_format: u32,
    pub image_base_type: BaseType,
    pub subroutine_list: Option<Rc<SubroutineList>>,
}

impl Default for Qualifier {
    fn default() -> Self {
        Self {
            flags: Flags::NONE,
            precision: Precision::None,
            depth_type: DepthLayout::None,
            align: None,
            invocations: None,
            location: None,
            index: None,
            component: None,
            max_vertices: None,
            stream: None,
            xfb_buffer: None,
            xfb_stride: None,
            out_xfb_stride: Default::default(),
            prim_type: 0,
            binding: None,
            offset: None,
            local_size: Default::default(),
            vertex_spacing: TessSpacing::Unspecified,
            ordering: 0,
            point_mode: false,
            vertices: None,
            image_format: 0,
            image_base_type: BaseType::Uint,
            subroutine_list: None,
        }
    }
}

impl Qualifier {
    pub fn has(&self, flags: Flags) -> bool {
        self.flags.has(flags)
    }

    pub fn has_interpolation(&self) -> bool {
        self.has(Flags::SMOOTH | Flags::FLAT | Flags::NOPERSPECTIVE)
    }

    /// Whether there is a qualifier that is a part of `layout()`.
    pub fn has_layout(&self) -> bool {
        self.has(
            Flags::ORIGIN_UPPER_LEFT
                | Flags::PIXEL_CENTER_INTEGER
                | Flags::DEPTH_TYPE
                | Flags::STD140
                | Flags::STD430
                | Flags::SHARED
                | Flags::COLUMN_MAJOR
                | Flags::ROW_MAJOR
                | Flags::PACKED
                | Flags::BINDLESS_SAMPLER
                | Flags::BINDLESS_IMAGE
                | Flags::BOUND_SAMPLER
                | Flags::BOUND_IMAGE
                | Flags::EXPLICIT_ALIGN
                | Flags::EXPLICIT_COMPONENT
                | Flags::EXPLICIT_LOCATION
                | Flags::EXPLICIT_IMAGE_FORMAT
                | Flags::EXPLICIT_INDEX
                | Flags::EXPLICIT_BINDING
                | Flags::EXPLICIT_OFFSET
                | Flags::EXPLICIT_STREAM
                | Flags::EXPLICIT_XFB_BUFFER
                | Flags::EXPLICIT_XFB_OFFSET
                | Flags::EXPLICIT_XFB_STRIDE,
        )
    }

    pub fn has_storage(&self) -> bool {
        self.has(
            Flags::CONSTANT
                | Flags::ATTRIBUTE
                | Flags::VARYING
                | Flags::IN
                | Flags::OUT
                | Flags::UNIFORM
                | Flags::BUFFER
                | Flags::SHARED_STORAGE,
        )
    }

    pub fn has_auxiliary_storage(&self) -> bool {
        self.has(Flags::CENTROID | Flags::SAMPLE | Flags::PATCH)
    }

    pub fn has_memory(&self) -> bool {
        self.has(
            Flags::COHERENT
                | Flags::VOLATILE
                | Flags::RESTRICT
                | Flags::READ_ONLY
                | Flags::WRITE_ONLY,
        )
    }

    pub fn is_subroutine_decl(&self) -> bool {
        self.has(Flags::SUBROUTINE) && self.subroutine_list.is_none()
    }
}
