// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The first half of the code generator for GM20B, from TGSI to optimized machine IR.
//!
//! The steps in order are [`from_tgsi`], [`legalize_pre_ssa`], [`convert_to_ssa`],
//! [`optimize_ssa`] and [`legalize_ssa`]. Behind the register allocation follow
//! [`legalize_post_ra`] and [`optimize_post_ra`].

#![forbid(unsafe_code)]

mod build;
mod convert;
mod legalize;
mod lower;
mod opt;
mod post_ra;
mod scan;
mod ssa;
mod tables;

use std::fmt;

pub use convert::from_tgsi;
pub use legalize::legalize_ssa;
pub use lower::legalize_pre_ssa;
pub use opt::{POST_RA_STEPS, SSA_STEPS, Step, optimize_post_ra, optimize_ssa};
pub use post_ra::legalize_post_ra;
pub use ssa::convert_to_ssa;
use uam_nv50::{InsnId, Program};
use uam_tgsi::Opcode;

/// Why a program cannot be compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no code for this instruction.
    Unsupported(Opcode),
    /// The program is not complete.
    Malformed(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(opcode) => {
                write!(f, "unhandled TGSI opcode: {}", opcode.name())
            }
            Self::Malformed(what) => write!(f, "malformed TGSI program: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// How many instructions read a result.
fn def_uses(prog: &Program, insn: InsnId, d: usize) -> usize {
    prog[insn].def(d).map_or(0, |def| prog[def].ref_count())
}
