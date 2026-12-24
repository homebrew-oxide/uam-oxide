// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use std::fmt;

use uam_nv50::ProgInfo;
use uam_tgsi::{Params, Program, Shader};
use uam_types::Stage;

use crate::dksh;

/// Compiles the source of one shader. A NUL ends the source.
#[doc(alias = "CompileGlsl")]
pub fn compile(_source: &[u8], _stage: Stage) -> Result<Compiled, Error> {
    Err(Error {
        messages: "error: this version cannot compile shaders yet\n".to_owned(),
    })
}

/// Why there is no code. The text has one or more lines, each with a line break.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    messages: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.messages)
    }
}

impl std::error::Error for Error {}

/// A shader that is ready to run.
#[doc(alias = "DekoCompiler")]
#[derive(Clone, Debug)]
pub struct Compiled {
    program: Program,
    info: ProgInfo,
    code: Vec<u64>,
    constants: Vec<u32>,
    warnings: String,
}

impl Compiled {
    /// Takes the results of the code generator.
    #[doc(hidden)]
    pub fn new(shader: Shader, info: ProgInfo, mut code: Vec<u64>) -> Self {
        let mut warnings = String::new();
        if info.io.fp64_rcprsq {
            warnings += "warning: program uses 64-bit floating point reciprocal/square root, for \
                         which only a rough approximation with 20 bits of mantissa is supported \
                         by hardware\n";
        }
        if info.io.int_divmod {
            warnings += "warning: program uses non-constant integer division/modulo, which is \
                         unsupported by hardware; floating point emulation with resulting loss \
                         of precision has been applied\n";
        }
        dksh::pad_code(&mut code);
        let Params { constants, .. } = shader.params;
        Self {
            program: shader.program,
            info,
            code,
            constants,
            warnings,
        }
    }

    /// The shader as a DKSH file.
    #[doc(alias = "OutputDksh")]
    pub fn dksh(&self) -> Vec<u8> {
        dksh::dksh(&self.info, &self.code, &self.constants)
    }

    /// The code alone.
    #[doc(alias = "OutputRawCode")]
    pub fn code(&self) -> Vec<u8> {
        self.code.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// The program in the language between the GLSL compiler and the code generator, as text.
    #[doc(alias = "OutputTgsi")]
    pub fn tgsi(&self) -> String {
        self.program.to_string()
    }

    /// Text for the user, empty or lines that each have a line break.
    pub fn warnings(&self) -> &str {
        &self.warnings
    }
}
