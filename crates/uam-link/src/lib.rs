// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Turns a compiled shader into a program that stands for itself.
//!
//! The linker of the original joins several shaders and stages. Here a program is always one
//! shader of one stage, so only the steps are left that look at a single shader: the size of
//! arrays without one, the layout of blocks, the locations of inputs and outputs, and the storage
//! of uniforms.

mod attributes;
mod blocks;
mod cs_derived;
mod explicit;
mod frag_data;
mod intrastage;
mod limits;
mod log;
mod named_blocks;
mod order;
mod program;
mod resource;
mod slots;
mod subroutines;
mod tess_level;
mod types;
mod uniforms;
mod usage;
mod varyings;

use uam_ir::{Declared, Inst, Ir, Shader, SigId, Uses, VarId, VarMode};
use uam_opt::{
    add_neg_to_sub, do_common_optimization, do_vec_index_to_swizzle, lower_clip_cull_distance,
    lower_const_arrays_to_uniforms, lower_discard_flow, lower_shared_reference,
    lower_ubo_reference, lower_vector_derefs, optimize_swizzles, propagate_invariance,
};
use uam_types::context::MAX_PATCH_VERTICES;
use uam_types::slots::varying_slot::VAR0;
use uam_types::{DepthLayout, Stage};

use log::Log;
pub use program::{Program, Uniform};
pub use resource::{Part, ResourceVisitor, visit_type, visit_variable};
pub use slots::Slots;

/// Links a shader, or returns the messages.
///
/// `observe` gets the program behind each step with the name of the step, to look at it.
#[doc(alias = "link_shaders")]
pub fn link(
    shader: Shader,
    observe: &mut dyn FnMut(&'static str, &Program),
) -> Result<Program, String> {
    let mut log = Log::default();
    let program = link_steps(shader, &mut log, observe);
    program.ok_or(log.text)
}

fn link_steps(
    shader: Shader,
    log: &mut Log,
    observe: &mut dyn FnMut(&'static str, &Program),
) -> Option<Program> {
    limits::check_size(&shader.ir, log);
    log.check()?;
    let strides = shader.transform_feedback_buffer_stride;
    let mut program = intrastage::link(shader, log)?;
    observe("intrastage", &program);
    let stage = program.stage;
    let is_old = program.version < if program.is_es { 300 } else { 130 };

    let locations = uniforms::check_locations(&program.ir, log);
    let has_subroutines = subroutines::check_functions(&program, log);
    log.check()?;
    if stage == Stage::TessEval {
        types::resize_inputs(&mut program.ir, stage, MAX_PATCH_VERTICES, log);
    }
    explicit::check_locations(&program, log);
    intrastage::check_uniform_blocks(&program, log);
    log.check()?;

    named_blocks::lower(&mut program.ir);
    observe("link-named_interface_blocks", &program);
    if stage == Stage::Fragment && !is_old {
        lower_discard_flow(&mut program.ir);
        observe("link-discard_flow", &program);
    }
    keep_declared(&mut program);
    limits::check_calls(&program.ir, log);
    log.check()?;
    lower_clip_cull_distance(&mut program.ir);
    observe("link-clip_cull_distance", &program);
    tess_level::lower(&mut program.ir, stage);
    observe("link-tess_level", &program);
    if stage == Stage::Vertex && program.is_es {
        attributes::assign_locations(&mut program, log, false)?;
    }
    optimize(&mut program.ir, stage);
    if lower_const_arrays_to_uniforms(&mut program.ir, stage) {
        optimize(&mut program.ir, stage);
    }
    propagate_invariance(&mut program.ir);
    limits::check_size(&program.ir, log);
    log.check()?;
    observe("link-optimised", &program);

    if is_old {
        limits::check_sampler_indexes(&program, log);
    }
    limits::check_streams(&program, log);
    set_depth_layout(&mut program);
    clear_locations(&mut program);
    attributes::assign_locations(&mut program, log, true)?;
    varyings::link(&mut program, strides, log)?;
    observe("link-varyings", &program);

    let (counts, subroutines) = uniforms::link(&mut program, locations, log)?;
    if !has_subroutines {
        subroutines::report_uniforms(&subroutines, log);
    }
    limits::check_resources(&program, &counts, log);
    subroutines::check_locations(&program, &subroutines, log);
    limits::check_images(&program, &counts, log);
    log.check()?;
    observe("link-uniforms", &program);

    lower_ubo_reference(
        &mut program.ir,
        &program.uniform_blocks,
        &program.storage_blocks,
    );
    observe("link-ubo_reference", &program);
    if stage == Stage::Compute {
        program.shared_size = lower_shared_reference(&mut program.ir);
        limits::check_shared_memory(program.shared_size, log);
    }
    limits::check_size(&program.ir, log);
    log.check()?;
    observe("link-shared_reference", &program);
    lower_vector_derefs(&mut program.ir, stage);
    observe("link-vector_derefs", &program);
    do_vec_index_to_swizzle(&mut program.ir);
    observe("link-vec_index_to_swizzle", &program);
    optimize_swizzles(&mut program.ir);
    observe("linked", &program);
    add_neg_to_sub(&mut program.ir);
    observe("link-add_neg_to_sub", &program);
    remove_unused_variables(&mut program.ir);
    observe("linked-dead", &program);
    Some(program)
}

fn optimize(ir: &mut Ir, stage: Stage) {
    while do_common_optimization(ir, true, false, stage) {}
}

/// Declared inputs and outputs stay, because the other stage may count on them.
#[doc(alias = "set_always_active_io")]
fn keep_declared(program: &mut Program) {
    let kept: &[_] = match program.stage {
        Stage::Vertex => &[VarMode::ShaderOut],
        Stage::Fragment => &[VarMode::ShaderIn],
        Stage::Compute => &[],
        _ => &[VarMode::ShaderIn, VarMode::ShaderOut],
    };
    let vars: Vec<_> = all_globals(&program.ir).collect();
    for var in vars {
        let data = &mut program.ir[var].data;
        if kept.contains(&data.mode) && data.how_declared != Declared::Implicitly {
            data.always_active_io = true;
        }
    }
}

#[doc(alias = "store_fragdepth_layout")]
fn set_depth_layout(program: &mut Program) {
    if program.stage == Stage::Fragment {
        let ir = &program.ir;
        let mut outputs = globals(ir, VarMode::ShaderOut).map(|var| &ir[var]);
        let depth = outputs.find(|var| var.name() == "gl_FragDepth");
        program.depth_layout = depth.map_or(DepthLayout::None, |var| var.data.depth_layout);
    }
}

/// Takes back the locations of everything that has no explicit one.
#[doc(alias = "link_invalidate_variable_locations")]
fn clear_locations(program: &mut Program) {
    if program.stage == Stage::Compute {
        return;
    }
    let vars: Vec<_> = all_globals(&program.ir).collect();
    for var in vars {
        let data = &mut program.ir[var].data;
        if !data.explicit_location {
            data.location = -1;
            data.location_frac = 0;
        }
        data.is_unmatched_generic_inout = !data.explicit_location || data.location >= VAR0;
    }
}

#[doc(alias = "dead_variable_visitor")]
fn remove_unused_variables(ir: &mut Ir) {
    for (var, uses) in Uses::of_list(ir, ir.body).vars {
        if uses.referenced == 0
            && matches!(ir[var].data.mode, VarMode::Auto | VarMode::Temporary)
            && let Some(node) = ir[var].node
        {
            ir.remove(node);
        }
    }
}

/// The global variables in the order of the shader.
fn all_globals(ir: &Ir) -> impl Iterator<Item = VarId> {
    ir.iter(ir.body).filter_map(|node| match ir[node] {
        Inst::Variable(var) => Some(var),
        _ => None,
    })
}

fn globals(ir: &Ir, mode: VarMode) -> impl Iterator<Item = VarId> {
    all_globals(ir).filter(move |&var| ir[var].data.mode == mode)
}

/// The global variable with this name.
#[doc(alias = "get_variable")]
fn global(ir: &Ir, name: &str) -> Option<VarId> {
    ir.iter(ir.body).find_map(|node| match ir[node] {
        Inst::Variable(var) if ir[var].data.mode != VarMode::Temporary => {
            (ir[var].name() == name).then_some(var)
        }
        _ => None,
    })
}

#[doc(alias = "_mesa_get_main_function_signature")]
fn main_signature(ir: &Ir) -> Option<SigId> {
    ir.iter(ir.body).find_map(|node| match ir[node] {
        Inst::Function(function) if ir[function].name == "main" => {
            let signatures = ir[function].signatures.iter().copied();
            { signatures }.find(|&sig| ir[sig].parameters.is_empty() && ir[sig].is_defined)
        }
        _ => None,
    })
}
