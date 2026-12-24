// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use std::fmt;

use uam_ir::Ir;
use uam_nv50::ProgInfo;
use uam_opt::*;
use uam_tgsi::{Params, Program, Shader};
use uam_to_tgsi::Linked;
use uam_types::Stage;
use uam_types::context::options::MAX_IF_DEPTH;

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

/// Links a shader that comes from the front end and makes the code.
#[doc(hidden)]
pub fn generate(shader: uam_ir::Shader) -> Result<Compiled, Error> {
    let mut messages = String::new();
    match generate_with(shader, &mut messages) {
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
fn generate_with(shader: uam_ir::Shader, messages: &mut String) -> Result<Compiled, String> {
    let linked = uam_link::link(shader, &mut link_passes)
        .map_err(|log| format!("Shader failed to link.\n{log}\n"))?;
    let shader = translate(linked, messages)?;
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

/// Removes everything from the IR of a linked shader that has no translation to TGSI.
#[doc(alias = "st_link_shader")]
fn lower(ir: &mut Ir, stage: Stage, blend_support: u32) {
    // Only fragment shaders cannot select an output with a variable index.
    if stage == Stage::Fragment {
        lower_variable_index_to_cond_assign(ir);
    }
    lower_64bit_integer_instructions(ir);
    lower_packing_builtins(ir);
    do_mat_op_to_vec(ir);
    lower_blend_equation_advanced(ir, blend_support);
    lower_instructions(ir, Lower::Missing);
    do_vec_index_to_cond_assign(ir);
    lower_vector_insert(ir, true);
    lower_quadop_vector(ir);
    lower_noise(ir);
    loop {
        let mut progress = do_common_optimization(ir, true, true, stage);
        progress |= lower_if_to_cond_assign(ir, stage, MAX_IF_DEPTH);
        if !progress {
            break;
        }
    }
    do_vec_index_to_cond_assign(ir);
}

fn translate(program: uam_link::Program, messages: &mut String) -> Result<Shader, String> {
    let uam_link::Program { stage, mut ir, .. } = program;
    lower(&mut ir, stage, program.blend_support);
    let slots = uam_link::Slots::of_shader(&ir, stage);
    lower_output_reads(&mut ir, stage);

    let opaque_index = program.uniforms.iter().map(|u| u.opaque_index);
    let linked = Linked {
        opaque_index: opaque_index.map(|i| i.unwrap_or(0).into()).collect(),
        sampler_units: program.sampler_units,
        image_units: program.image_units.into(),
        uniform_blocks: program.uniform_blocks,
        storage_blocks: program.storage_blocks,
        clip_distances: program.clip_distance_array_size,
        cull_distances: program.cull_distance_array_size,
        layer_viewport_relative: program.layer_viewport_relative,
        early_fragment_tests: program.early_fragment_tests,
        depth_layout: program.depth_layout,
        info: program.info,
        shared_size: program.shared_size,
    };
    let slots = uam_to_tgsi::Slots {
        inputs_read: slots.inputs_read,
        dual_slot_inputs: slots.dual_slot_inputs,
        outputs_written: slots.outputs_written,
        secondary_outputs_written: slots.secondary_outputs_written,
        patch_inputs_read: slots.patch_inputs_read,
        patch_outputs_written: slots.patch_outputs_written,
        system_values_read: slots.system_values_read,
    };
    let translation =
        uam_to_tgsi::translate(&ir, stage, &linked, slots).map_err(|e| e.to_string())?;
    *messages += &translation.warnings;
    Ok(translation.shader)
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
