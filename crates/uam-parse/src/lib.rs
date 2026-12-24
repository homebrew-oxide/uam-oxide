// SPDX-License-Identifier: MIT

//! Reads GLSL: the preprocessor, the lexer and the parser that makes the syntax tree.

mod directive;
mod lr;
mod preprocess;

pub use preprocess::{Preprocessed, preprocess};
