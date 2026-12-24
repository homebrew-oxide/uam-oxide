// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The end of the code generator: from the machine IR in SSA form to the code of GM20B.
//!
//! [`allocate_registers`] gives each value a register. If there are not enough of them, it moves
//! values to memory. After some more passes over the machine IR [`emit`] writes the code, and
//! [`pad`] fills it up to the size that the hardware needs.

mod emit;
mod encode;
mod latency;
mod regalloc;
mod sched;

pub use emit::{EmitError, emit, pad};
pub use regalloc::{RegAllocError, allocate_registers};
