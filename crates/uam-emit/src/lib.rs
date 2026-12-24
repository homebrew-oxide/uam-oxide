// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The end of the code generator: from the machine IR in SSA form to the code of GM20B.
//!
//! [`allocate_registers`] gives each value a register. If there are not enough of them, it moves
//! values to memory.

mod regalloc;

pub use regalloc::{RegAllocError, allocate_registers};
