// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

//! Small enums that the AST, the IR and the types share.

/// Defines an enum whose variants count up from 0, with a conversion from the number.
#[macro_export]
macro_rules! numbered_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis enum $name { $($(#[$vmeta])* $variant),* }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            pub fn from_number(number: u32) -> Option<Self> {
                Self::ALL.get(number as usize).copied()
            }
        }
    };
}

/// Like [`numbered_enum!`], and each variant has the name that it gets in a text.
#[macro_export]
macro_rules! named_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),* $(,)? }) => {
        $crate::numbered_enum! { $(#[$meta])* $vis enum $name { $($(#[$vmeta])* $variant),* } }

        impl $name {
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $text),* }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($text => Some(Self::$variant),)* _ => None }
            }
        }
    };
}

numbered_enum! {
    #[doc(alias = "gl_shader_stage")]
    pub enum Stage { Vertex, TessCtrl, TessEval, Geometry, Fragment, Compute }
}

impl Stage {
    /// The name in messages.
    #[doc(alias = "_mesa_shader_stage_to_string")]
    pub fn name(self) -> &'static str {
        match self {
            Self::Vertex => "vertex",
            Self::TessCtrl => "tessellation control",
            Self::TessEval => "tessellation evaluation",
            Self::Geometry => "geometry",
            Self::Fragment => "fragment",
            Self::Compute => "compute",
        }
    }

    /// The stages in the order that TGSI and the code generator number them in.
    #[doc(alias = "pipe_shader_type")]
    pub const PIPE_ORDER: [Self; 6] = [
        Self::Vertex,
        Self::Fragment,
        Self::Geometry,
        Self::TessCtrl,
        Self::TessEval,
        Self::Compute,
    ];

    /// The number in [`PIPE_ORDER`](Self::PIPE_ORDER).
    pub fn pipe_number(self) -> u32 {
        match self {
            Self::Vertex => 0,
            Self::Fragment => 1,
            Self::Geometry => 2,
            Self::TessCtrl => 3,
            Self::TessEval => 4,
            Self::Compute => 5,
        }
    }
}

numbered_enum! {
    #[doc(alias = "glsl_interp_mode")]
    #[derive(Default)]
    pub enum InterpMode {
        #[default]
        None,
        Smooth,
        Flat,
        NoPerspective,
    }
}

numbered_enum! {
    #[doc(alias = "glsl_matrix_layout")]
    #[derive(Default)]
    pub enum MatrixLayout {
        #[default]
        Inherited,
        ColumnMajor,
        RowMajor,
    }
}

impl MatrixLayout {
    /// Whether a member with this layout is row major inside of something that is `outer`.
    pub fn row_major(self, outer: bool) -> bool {
        match self {
            Self::Inherited => outer,
            Self::ColumnMajor => false,
            Self::RowMajor => true,
        }
    }
}

numbered_enum! {
    #[doc(alias = "glsl_interface_packing")]
    pub enum Packing { Std140, Shared, Packed, Std430 }
}

numbered_enum! {
    #[derive(Default)]
    pub enum Precision {
        #[default]
        None,
        High,
        Medium,
        Low,
    }
}

numbered_enum! {
    /// How far a shader may move the depth of a fragment.
    #[doc(alias = "ir_depth_layout")]
    #[doc(alias = "gl_frag_depth_layout")]
    #[derive(Default)]
    pub enum DepthLayout {
        #[default]
        None,
        Any,
        Greater,
        Less,
        Unchanged,
    }
}

numbered_enum! {
    #[doc(alias = "gl_tess_spacing")]
    #[derive(Default)]
    pub enum TessSpacing {
        #[default]
        Unspecified,
        Equal,
        FractionalOdd,
        FractionalEven,
    }
}
