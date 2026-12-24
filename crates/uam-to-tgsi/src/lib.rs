// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

//! Translates the GLSL IR of a linked shader to TGSI.
//!
//! [`lower`] takes the IR of the linker apart until only operations are left that TGSI has.
//! [`translate`] walks over the result and makes a list of instructions with registers of its own,
//! makes the list shorter and builds the [`Shader`] from it.

#![forbid(unsafe_code)]

mod inst;
mod limits;
mod lower;
mod params;
mod passes;
mod reg;
mod shrink;
mod translate;
mod visit;

use std::fmt;

use uam_ir::{Inst, Ir};
use uam_link::Program;
use uam_tgsi::Shader;

pub use lower::lower;

#[derive(Clone, Debug)]
pub struct Translation {
    pub shader: Shader,
    /// Text for the user, empty or lines that each have a line break.
    pub warnings: String,
}

/// Why a shader cannot be translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The shader needs something that deko3d does not have. The text has one or more lines, each
    /// with a line break.
    Unsupported(String),
    /// The IR has something that has no translation.
    Invalid(&'static str),
    /// Values or statements are nested too deep.
    TooDeep,
    /// The shader needs too many instructions or registers.
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(messages) => f.write_str(messages),
            Self::Invalid(what) => writeln!(f, "error: cannot translate {what}"),
            Self::TooDeep => writeln!(f, "error: shader is nested too deep"),
            Self::TooLarge => writeln!(f, "error: shader is too large"),
        }
    }
}

impl std::error::Error for Error {}

/// Translates a shader that [`lower`] has prepared.
#[doc(alias = "get_mesa_program_tgsi")]
#[doc(alias = "st_translate_program")]
pub fn translate(linked: &Program) -> Result<Translation, Error> {
    if linked.ir.is_too_large() {
        return Err(Error::TooLarge);
    }
    let params = params::Parameters::new(&linked.ir)?;
    let mut code = visit::visit(linked, params)?;
    code.copy_propagate(linked.stage);
    while code.eliminate_dead_code() > 0 {}
    code.renumber_registers();

    let mut messages = String::new();
    let coord = frag_coord(&linked.ir);
    if coord.is_some_and(|(origin_upper_left, _)| origin_upper_left) {
        messages += "warning: origin_upper_left has no effect\n";
    }
    if coord.is_some_and(|(_, pixel_center_integer)| pixel_center_integer) {
        messages += "error: pixel_center_integer is not supported\n";
        return Err(Error::Unsupported(messages));
    }
    let shader = translate::translate(&mut code, linked)?;
    if !code.params.driver_uniforms.is_empty() {
        for uniform in &code.params.driver_uniforms {
            messages += &format!(
                "error: uniform '{}' in driver constbuf (c[0x1][0x{:03x}]) not supported\n",
                uniform.name,
                16 * uniform.parameter,
            );
        }
        return Err(Error::Unsupported(messages));
    }
    Ok(Translation {
        shader,
        warnings: messages,
    })
}

/// The layout of `gl_FragCoord`: whether the origin is the upper left corner, and whether the
/// centers of pixels are integers.
fn frag_coord(ir: &Ir) -> Option<(bool, bool)> {
    let variables = ir.iter(ir.body).filter_map(|node| match ir[node] {
        Inst::Variable(id) => Some(&ir[id]),
        _ => None,
    });
    variables
        .filter(|var| var.name() == "gl_FragCoord")
        .map(|var| (var.data.origin_upper_left, var.data.pixel_center_integer))
        .last()
}
