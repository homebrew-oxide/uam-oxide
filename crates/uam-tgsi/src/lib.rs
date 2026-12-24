// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.

//! TGSI, the form of a shader between the GLSL frontend and the code generator.
//!
//! A [`Program`] is a list of declarations, immediates, properties and instructions. [`Program::encode`]
//! and [`Program::decode`] convert it to and from the 32-bit words of the original, and its
//! [`Display`](std::fmt::Display) output is the text that `uam --tgsi` writes.

mod format;
mod info;
mod opcode;
mod shader;
mod text;
mod token;
mod words;

pub use format::Format;
pub use info::{Info, OutputMode, ValueType};
pub use opcode::Opcode;
pub use shader::{Params, Shader};
pub use token::*;
pub use words::DecodeError;
