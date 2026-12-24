// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

//! Compiles GLSL shaders for deko3d on the Nintendo Switch.
//!
//! [`compile`] takes the source of one shader. [`Compiled::dksh`] is the file that deko3d loads.

mod compile;
mod dksh;
mod header;

pub use compile::{Compiled, Error, compile, compile_tree};
pub use uam_types::Stage;
