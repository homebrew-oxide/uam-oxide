// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use std::panic::resume_unwind;
use std::{fmt, thread};

use uam_nv50::ProgInfo;
use uam_opt::optimize_shader;
use uam_tgsi::{Params, Program, Shader};
use uam_types::Stage;

use crate::dksh;

/// The original always uses the highest level.
const OPT_LEVEL: u8 = 3;

/// The deepest trees that the parser accepts need up to 32 MiB, and up to 140 MiB if the compiler
/// is built without optimization. Pages that are never touched cost nothing.
const STACK: usize = 256 << 20;

/// Compiles the source of one shader. A NUL ends the source.
#[doc(alias = "CompileGlsl")]
pub fn compile(source: &[u8], stage: Stage) -> Result<Compiled, Error> {
    thread::scope(|scope| {
        let work = || compile_here(source, stage);
        match thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, work)
        {
            Ok(thread) => thread.join().unwrap_or_else(|e| resume_unwind(e)),
            Err(error) => Err(Error {
                messages: format!("error: could not start a thread: {error}\n"),
            }),
        }
    })
}

fn compile_here(source: &[u8], stage: Stage) -> Result<Compiled, Error> {
    let mut messages = String::new();
    match compile_with(source, stage, &mut messages) {
        Ok(compiled) => Ok(Compiled {
            warnings: messages,
            ..compiled
        }),
        Err(error) => {
            messages += &error;
            Err(Error { messages })
        }
    }
}

/// `messages` gets the warnings.
fn compile_with(source: &[u8], stage: Stage, messages: &mut String) -> Result<Compiled, String> {
    let source = source.split(|&byte| byte == 0).next().unwrap_or_default();
    let mut state = uam_parse::parse(source, stage);
    let Some(mut shader) = uam_hir::compile(&mut state) else {
        return Err(format!("Shader failed to compile.\n{}\n", state.info_log));
    };
    optimize_shader(&mut shader.ir, stage);
    let mut linked = uam_link::link(shader, &mut |_, _| {})
        .map_err(|log| format!("Shader failed to link.\n{log}\n"))?;
    uam_to_tgsi::lower(&mut linked, &mut |_, _| {});
    let translation = uam_to_tgsi::translate(&linked).map_err(|e| e.to_string())?;
    *messages += &translation.warnings;
    let shader = translation.shader;
    let (info, code) =
        generate_code(&shader).map_err(|e| format!("Error compiling program: {e}\n"))?;
    if info.io.fp64_rcprsq {
        *messages += "warning: program uses 64-bit floating point reciprocal/square root, for \
                      which only a rough approximation with 20 bits of mantissa is supported by \
                      hardware\n";
    }
    if info.io.int_divmod {
        *messages += "warning: program uses non-constant integer division/modulo, which is \
                      unsupported by hardware; floating point emulation with resulting loss of \
                      precision has been applied\n";
    }
    Ok(Compiled::new(shader, info, code))
}

/// The error is the number that the original prints.
#[doc(alias = "nv50_ir_generate_code")]
fn generate_code(shader: &Shader) -> Result<(ProgInfo, Vec<u64>), i32> {
    let mut info = ProgInfo::new(shader.program.stage, OPT_LEVEL);
    info.vertex_locations
        .clone_from(&shader.params.vertex_locations);
    info.bin.smem_size = shader.params.shared_size;
    let mut prog = uam_codegen::from_tgsi(&shader.program, info).map_err(|_| -2)?;
    prog.parse_driver_info();
    uam_codegen::legalize_pre_ssa(&mut prog);
    uam_codegen::convert_to_ssa(&mut prog);
    uam_codegen::optimize_ssa(&mut prog, OPT_LEVEL.into());
    uam_codegen::legalize_ssa(&mut prog);
    uam_emit::allocate_registers(&mut prog).map_err(|_| -4)?;
    uam_codegen::legalize_post_ra(&mut prog);
    uam_codegen::optimize_post_ra(&mut prog, OPT_LEVEL.into());
    let code = uam_emit::emit(&mut prog).map_err(|_| -5)?;
    Ok((prog.driver, code))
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
        uam_emit::pad(&mut code);
        let Params { constants, .. } = shader.params;
        Self {
            program: shader.program,
            info,
            code,
            constants,
            warnings: String::new(),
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
