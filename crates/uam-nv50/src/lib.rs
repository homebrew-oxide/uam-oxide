// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The machine IR: the program between TGSI and the code of the GPU of the Switch (GM20B).
//!
//! A [`Program`] owns all [`Value`]s, [`Insn`]s and [`Block`]s, which refer to each other by number.
//! [`Builder`] makes new instructions, and the methods of [`Program`] that start with `is_` or
//! `insn_can_` tell what the hardware is able to do. The program is one function, as the GLSL
//! compiler inlines all calls.

mod block;
mod build;
mod enums;
mod graph;
mod info;
mod insn;
mod op;
mod program;
mod query;
mod target;
mod text;
mod util;
mod value;
mod varying;

pub use block::{Block, BlockId};
pub use build::{Builder, DataArray, Location, ValueMap};
pub use enums::*;
pub use graph::{EdgeKind, Graph, NodeId};
pub use info::{
    BinInfo, ComputeProp, FragmentProp, GeometryProp, IoInfo, ProgInfo, TessProp, Varying,
    VertexProp,
};
pub use insn::{Extra, Flow, FlowTarget, Insn, InsnId, Src, Tex, TexInsn};
pub use op::{Op, OpClass};
pub use program::{Function, Pass, Program};
pub use util::{BitSet, Interval};
pub use value::{DefRef, Storage, UseRef, Value, ValueId};
