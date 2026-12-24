// SPDX-License-Identifier: MIT

//! What a shader may need. The original has no limits here and runs out of stack or memory.

/// How deep values and statements may nest.
pub const MAX_DEPTH: u32 = 10_000;
pub const MAX_INSTRUCTIONS: usize = 1 << 20;
/// Temporaries before the ones that are not needed are removed.
pub const MAX_TEMPORARIES: u32 = 1 << 22;
pub const MAX_PARAMETERS: usize = 1 << 15;
