// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

//! Types and constants of GLSL, shared by all parts of the shader compiler.
//!
//! [`text`] and [`TypeWriter`] are the base of the text form that every data structure between two
//! parts of the compiler has.

mod builtin;
pub mod context;
pub mod enums;
pub mod gl;
mod order;
pub mod slots;
pub mod text;
mod type_text;
pub mod types;

pub use enums::{DepthLayout, InterpMode, MatrixLayout, Packing, Precision, Stage, TessSpacing};
pub use order::{hash_order, table_order};
pub use type_text::{TypeReader, TypeWriter, enum_attr};
pub use types::{BaseType, ConversionRules, Fields, FunctionParam, SamplerDim, StructField, Type};
