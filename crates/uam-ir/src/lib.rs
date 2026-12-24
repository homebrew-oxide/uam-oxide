// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! The intermediate representation of GLSL.
//!
//! An [`Ir`] owns everything and hands out numbers. Instructions stand in doubly linked lists, so
//! they can be added and removed while someone walks over a list. Values ([`Rvalue`]) are plain
//! trees that belong to their instruction.
//!
//! [`write`] and [`read`] give a shader a text form that keeps everything.

pub mod build;
mod calls;
mod clone;
mod constant;
mod evaluate;
mod inline;
mod int64;
mod intrinsic;
mod ir;
mod op;
mod refcount;
mod rvalue;
mod shader;
mod text;
pub mod visit;

pub use calls::{CallGraph, prototype};
pub use clone::CloneMap;
pub use constant::Constant;
pub use inline::generate_inline;
pub use int64::int64_function;
pub use intrinsic::Intrinsic;
pub use ir::*;
pub use op::Op;
pub use refcount::{Uses, VarUses};
pub use rvalue::*;
pub use shader::{Block, BlockMember, Shader, StageInfo};
pub use text::{read, write};
