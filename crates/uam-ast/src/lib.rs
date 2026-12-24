// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

//! The syntax tree of GLSL and what the parser knows about a shader besides it.
//!
//! [`write`] and [`read`] give the tree a text form. It keeps everything that the next part of the
//! compiler looks at.

mod extension;
mod node;
mod qualifier;
mod state;
mod symbols;
mod text;

pub use extension::{Extension, Extensions};
pub use node::*;
pub use qualifier::{Flags, Qualifier};
pub use state::{State, version_string};
pub use symbols::{BlockKind, SymbolTable};
pub use text::{read, write};
