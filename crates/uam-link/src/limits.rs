// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Checks that the program does not need more than there is.

use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Block, CallGraph, Inst, Ir, NodeId, Rvalue, StageInfo, VarMode};
use uam_types::context::stage::{
    MAX_COMBINED_UNIFORM_COMPONENTS, MAX_IMAGE_UNIFORMS, MAX_SHADER_STORAGE_BLOCKS,
    MAX_TEXTURE_IMAGE_UNITS, MAX_UNIFORM_BLOCKS, MAX_UNIFORM_COMPONENTS,
};
use uam_types::context::{
    MAX_COMBINED_IMAGE_UNIFORMS, MAX_COMBINED_SHADER_OUTPUT_RESOURCES,
    MAX_COMBINED_SHADER_STORAGE_BLOCKS, MAX_COMBINED_UNIFORM_BLOCKS,
    MAX_COMPUTE_SHARED_MEMORY_SIZE, MAX_SHADER_STORAGE_BLOCK_SIZE, MAX_UNIFORM_BLOCK_SIZE,
    MAX_VERTEX_STREAMS,
};
use uam_types::{Stage, gl};

use crate::uniforms::Counts;
use crate::{Log, Program, globals};

/// Every call becomes a copy of its function, so functions that call others more than once can grow
/// without end.
#[doc(alias = "detect_recursion_linked")]
pub(crate) fn check_calls(ir: &Ir, log: &mut Log) {
    /// The original needs about a gigabyte for this many instructions, values and variables.
    const MAX_SIZE: u64 = 10 << 20;
    let graph = CallGraph::new(ir);
    for sig in graph.recursive() {
        let prototype = ir.prototype(sig);
        log.error(&format!("function `{prototype}' has static recursion.\n"));
    }
    if graph.inlined_size() > MAX_SIZE {
        log.error("the calls of functions make the shader too large\n");
    }
}

pub(crate) fn check_shared_memory(size: u32, log: &mut Log) {
    if size > MAX_COMPUTE_SHARED_MEMORY_SIZE {
        log.error(&format!(
            "Too much shared memory used ({size}/{MAX_COMPUTE_SHARED_MEMORY_SIZE})\n"
        ));
    }
}

/// Unrolled loops and copies of arrays can also be too much.
pub(crate) fn check_size(ir: &Ir, log: &mut Log) {
    if ir.is_too_large() {
        log.error("the shader is too large\n");
    }
}

pub(crate) fn check_resources(program: &Program, counts: &Counts, log: &mut Log) {
    let stage = program.stage.name();
    if counts.samplers > MAX_TEXTURE_IMAGE_UNITS.into() {
        log.error(&format!("Too many {stage} shader texture samplers\n"));
    }
    if counts.components > MAX_UNIFORM_COMPONENTS.into() {
        log.error(&format!(
            "Too many {stage} shader default uniform block components\n"
        ));
    }
    let blocks = program.uniform_blocks.iter();
    let combined = blocks.fold(counts.components, |sum, block| {
        sum + u64::from(block.size / 4)
    });
    if combined > MAX_COMBINED_UNIFORM_COMPONENTS.into() {
        log.error(&format!("Too many {stage} shader uniform components\n"));
    }
    let uniform_blocks = program.uniform_blocks.len();
    let storage_blocks = program.storage_blocks.len();
    for (count, max, what) in [
        (uniform_blocks, MAX_UNIFORM_BLOCKS, "uniform blocks"),
        (
            storage_blocks,
            MAX_SHADER_STORAGE_BLOCKS,
            "shader storage blocks",
        ),
    ] {
        if count > max as usize {
            log.error(&format!("Too many {stage} {what} ({count}/{max})\n"));
        }
    }
    for (count, max, what) in [
        (
            uniform_blocks,
            MAX_COMBINED_UNIFORM_BLOCKS,
            "uniform blocks",
        ),
        (
            storage_blocks,
            MAX_COMBINED_SHADER_STORAGE_BLOCKS,
            "shader storage blocks",
        ),
    ] {
        if count > max as usize {
            log.error(&format!("Too many combined {what} ({count}/{max})\n"));
        }
    }
    check_block_sizes(
        &program.uniform_blocks,
        MAX_UNIFORM_BLOCK_SIZE,
        "Uniform block",
        log,
    );
    check_block_sizes(
        &program.storage_blocks,
        MAX_SHADER_STORAGE_BLOCK_SIZE,
        "Shader storage block",
        log,
    );
}

fn check_block_sizes(blocks: &[Block], max: u32, what: &str, log: &mut Log) {
    for block in blocks {
        if block.size > max {
            log.error(&format!(
                "{what} {} too big ({}/{max})\n",
                block.name, block.size as i32
            ));
        }
    }
}

#[doc(alias = "check_image_resources")]
pub(crate) fn check_images(program: &Program, counts: &Counts, log: &mut Log) {
    let images = counts.images;
    if images > MAX_IMAGE_UNIFORMS.into() {
        log.error(&format!(
            "Too many {} shader image uniforms ({images} > {MAX_IMAGE_UNIFORMS})\n",
            program.stage.name()
        ));
    }
    if images > MAX_COMBINED_IMAGE_UNIFORMS.into() {
        log.error("Too many combined image uniforms\n");
    }
    let mut outputs = 0;
    if program.stage == Stage::Fragment {
        for var in globals(&program.ir, VarMode::ShaderOut) {
            outputs += u64::from(program.ir[var].ty.count_attribute_slots(false));
        }
    }
    let combined = images + outputs + program.storage_blocks.len() as u64;
    if combined > MAX_COMBINED_SHADER_OUTPUT_RESOURCES.into() {
        log.error(
            "Too many combined image uniforms, shader storage  buffers and fragment outputs\n",
        );
    }
}

/// Looks for an array of samplers with an index that is no constant.
#[doc(alias = "dynamic_sampler_array_indexing_visitor")]
struct DynamicSamplers;

impl Visitor for DynamicSamplers {
    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        if let Rvalue::Index(index) = value
            && let Some(var) = value.variable_referenced()
            && ir[var].ty.contains_sampler()
            && index.index.evaluate(ir).is_none()
        {
            return Flow::Stop;
        }
        Flow::Continue
    }
}

#[doc(alias = "validate_sampler_array_indexing")]
pub(crate) fn check_sampler_indexes(program: &Program, log: &mut Log) {
    if program.version < if program.is_es { 300 } else { 130 }
        && visit_list(&mut DynamicSamplers, &program.ir, program.ir.body) == Flow::Stop
    {
        log.warning(&format!(
            "sampler arrays indexed with non-constant expressions is forbidden in GLSL {} {}",
            if program.is_es { "ES" } else { "" },
            program.version
        ));
    }
}

/// Looks for vertex streams.
#[doc(alias = "find_emit_vertex_visitor")]
#[derive(Default)]
struct FindStreams {
    invalid: Option<(&'static str, i32)>,
    uses_streams: bool,
}

impl Visitor for FindStreams {
    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        let (function, stream) = match &ir[node] {
            Inst::EmitVertex(stream) => ("EmitStreamVertex", stream),
            Inst::EndPrimitive(stream) => ("EndStreamPrimitive", stream),
            _ => return Flow::Continue,
        };
        let stream = stream.as_constant().map_or(0, |stream| stream.i32(0));
        if !(0..MAX_VERTEX_STREAMS as i32).contains(&stream) {
            self.invalid = Some((function, stream));
            return Flow::Stop;
        }
        self.uses_streams |= stream != 0;
        Flow::Continue
    }
}

#[doc(alias = "validate_geometry_shader_emissions")]
pub(crate) fn check_streams(program: &Program, log: &mut Log) {
    let StageInfo::Geometry { output_type, .. } = program.info else {
        return;
    };
    let mut streams = FindStreams::default();
    visit_list(&mut streams, &program.ir, program.ir.body);
    if let Some((function, stream)) = streams.invalid {
        log.error(&format!(
            "Invalid call {function}({stream}). Accepted values for the stream parameter are in \
             the range [0, {}].\n",
            MAX_VERTEX_STREAMS - 1
        ));
    }
    if streams.uses_streams && output_type != gl::POINTS as i32 {
        log.error("EmitStreamVertex(n) and EndStreamPrimitive(n) with n>0 requires point output\n");
    }
}
