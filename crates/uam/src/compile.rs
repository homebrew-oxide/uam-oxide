// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use std::fmt;

use uam_ast::State;
use uam_nv50::ProgInfo;
use uam_opt::*;
use uam_tgsi::{Params, Program, Shader};
use uam_types::Stage;

use crate::dksh;

/// The original always uses the highest level.
const OPT_LEVEL: u8 = 3;

/// Compiles the source of one shader. A NUL ends the source.
#[doc(alias = "CompileGlsl")]
pub fn compile(_source: &[u8], _stage: Stage) -> Result<Compiled, Error> {
    Err(Error {
        messages: "error: this version cannot compile shaders yet\n".to_owned(),
    })
}

/// Compiles a shader that the parser has read.
#[doc(hidden)]
pub fn compile_tree(mut state: State) -> Result<Compiled, Error> {
    let mut messages = String::new();
    match compile_with(&mut state, &mut messages) {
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
fn compile_with(state: &mut State, messages: &mut String) -> Result<Compiled, String> {
    let Some(mut shader) = uam_hir::compile(state) else {
        return Err(format!("Shader failed to compile.\n{}\n", state.info_log));
    };
    optimize_shader(&mut shader.ir, shader.stage);
    let mut linked = uam_link::link(shader, &mut link_passes)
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

/// The passes between the steps of the linker.
fn link_passes(step: &str, program: &mut uam_link::Program) {
    let stage = program.stage;
    let ir = &mut program.ir;
    match step {
        "link-discard_flow" => lower_discard_flow(ir),
        "link-clip_cull_distance" => _ = lower_clip_cull_distance(ir),
        "link-optimised" => {
            while do_common_optimization(ir, true, false, stage) {}
            if lower_const_arrays_to_uniforms(ir, stage) {
                while do_common_optimization(ir, true, false, stage) {}
            }
            propagate_invariance(ir);
        }
        "linked" => {
            lower_ubo_reference(ir, &program.uniform_blocks, &program.storage_blocks);
            if stage == Stage::Compute {
                program.shared_size = lower_shared_reference(ir);
            }
            lower_vector_derefs(ir, stage);
            do_vec_index_to_swizzle(ir);
            optimize_swizzles(ir);
        }
        "link-add_neg_to_sub" => add_neg_to_sub(ir),
        _ => {}
    }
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
    let code = uam_emit::emit(&mut prog);
    if code.is_empty() {
        return Err(-5);
    }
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
