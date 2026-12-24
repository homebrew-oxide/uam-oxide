// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! The first step: from the global declarations of a shader to a program with a `main` that does
//! everything and types that have a size.

use std::collections::HashMap;

use uam_ir::visit::{Flow, VisitorMut, visit_list_mut};
use uam_ir::{Declared, Inst, Intrinsic, Ir, NodeId, Shader, SigId, StageInfo, VarMode, Variable};
use uam_types::context::MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS;
use uam_types::slots::varying_slot::VAR0;
use uam_types::{DepthLayout, Stage, TessSpacing, Type, gl};

use crate::blocks::link_uniform_blocks;
use crate::types::{resize_inputs, size_arrays};
use crate::usage::check_outputs;
use crate::{Log, Program, all_globals, cs_derived, main_signature};

/// Primitives that the shader does not declare.
const PRIM_UNKNOWN: i32 = 16;

#[doc(alias = "link_intrastage_shaders")]
pub(crate) fn link(mut shader: Shader, log: &mut Log) -> Option<Program> {
    check_interface_blocks(&shader, log);
    log.check()?;
    let mut ir = std::mem::take(&mut shader.ir);
    // The copy drops the names of variables that became temporary, and gives values the types of
    // their variables.
    ir.body = ir.clone_list(ir.body);
    let Some(main) = main_signature(&ir) else {
        log.error(&format!("{} shader lacks `main'\n", shader.stage.name()));
        return None;
    };
    let info = stage_info(&shader, log);
    if shader.stage != Stage::Fragment {
        check_xfb_strides(&shader, log);
    }
    if shader.bindless_sampler && shader.bound_sampler
        || shader.bindless_image && shader.bound_image
    {
        log.error(
            "both bindless_sampler and bound_sampler, or bindless_image and bound_image, can't be \
             declared at global scope",
        );
    }
    move_into_main(&mut ir, main);
    link_function_calls(&mut ir, log)?;
    size_arrays(&mut ir);
    let [uniform_blocks, storage_blocks] = link_uniform_blocks(&mut ir, log);
    log.check()?;
    if let StageInfo::Geometry { input_type, .. } = info {
        resize_inputs(&mut ir, shader.stage, vertices(input_type), log);
    }
    let has_layout = shader.version >= 150 || shader.arb_fragment_coord_conventions_enable;
    let mut program = Program {
        stage: shader.stage,
        version: shader.version,
        is_es: shader.is_es,
        ir,
        info,
        early_fragment_tests: shader.stage == Stage::Fragment
            && has_layout
            && (shader.early_fragment_tests || shader.post_depth_coverage),
        depth_layout: DepthLayout::None,
        blend_support: if has_layout { shader.blend_support } else { 0 },
        shared_size: 0,
        uniform_blocks,
        storage_blocks,
        uniforms: Vec::new(),
        num_textures: 0,
        num_images: 0,
        sampler_units: [0; 32],
        image_units: [0; 32],
        clip_distance_array_size: 0,
        cull_distance_array_size: 0,
        layer_viewport_relative: shader.redeclares_gl_layer && shader.layer_viewport_relative,
    };
    cs_derived::lower(&mut program);
    check_outputs(&mut program, log);
    log.check()?;
    Some(program)
}

#[doc(alias = "vertices_per_prim")]
fn vertices(primitive: i32) -> u32 {
    match primitive as u32 {
        gl::POINTS => 1,
        gl::LINES => 2,
        gl::LINES_ADJACENCY => 4,
        gl::TRIANGLES_ADJACENCY => 6,
        _ => 3,
    }
}

/// Blocks of one kind with the same location or name have to be the same.
#[doc(alias = "validate_intrastage_interface_blocks")]
fn check_interface_blocks(shader: &Shader, log: &mut Log) {
    let ir = &shader.ir;
    let mut known = HashMap::new();
    for var in all_globals(ir).map(|var| &ir[var]) {
        let Some(block) = var.interface_type() else {
            continue;
        };
        let first = *known
            .entry((var.data.mode, block_key(var, block)))
            .or_insert(var);
        if !same_block(shader.is_es, shader.version, first, var) {
            log.error(&format!(
                "definitions of interface block `{}' do not match\n",
                block.name()
            ));
            return;
        }
    }
}

/// Uniform blocks and storage blocks with the same name have to be the same too.
#[doc(alias = "validate_interstage_uniform_blocks")]
pub(crate) fn check_uniform_blocks(program: &Program, log: &mut Log) {
    let ir = &program.ir;
    let mut known = HashMap::new();
    for var in all_globals(ir).map(|var| &ir[var]) {
        let Some(block) = var.interface_type() else {
            continue;
        };
        if !matches!(var.data.mode, VarMode::Uniform | VarMode::ShaderStorage) {
            continue;
        }
        let first = *known.entry(block_key(var, block)).or_insert(var);
        if !same_block(program.is_es, program.version, first, var) {
            log.error(&format!(
                "definitions of uniform block `{}' do not match\n",
                block.name()
            ));
            return;
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
enum BlockKey {
    Location(i32),
    Name(&'static str),
}

fn block_key(var: &Variable, block: Type) -> BlockKey {
    if var.data.explicit_location && var.data.location >= VAR0 {
        BlockKey::Location(var.data.location)
    } else {
        BlockKey::Name(block.without_array().name())
    }
}

#[doc(alias = "intrastage_match")]
fn same_block(is_es: bool, version: u32, a: &Variable, b: &Variable) -> bool {
    let members = |var: &Variable| var.interface_type().map_or(&[][..], |ty| ty.members());
    // Without an explicit location the blocks have the same name, so they are the same in one
    // shader. Structures without a common name can still be equal in OpenGL ES.
    let same_members = || {
        members(a).len() == members(b).len()
            && members(a).iter().zip(members(b)).all(|(a, b)| {
                a.ty == b.ty
                    && a.name == b.name
                    && a.location == b.location
                    && a.patch == b.patch
                    && a.interpolation == b.interpolation
                    && (version >= 310 || a.centroid == b.centroid)
            })
    };
    let implicit = |var: &Variable| var.data.how_declared == Declared::Implicitly;
    if a.interface_type() != b.interface_type()
        && !(implicit(a) && implicit(b))
        && !(is_es && same_members())
    {
        return false;
    }
    let named_apart = a.is_interface_instance()
        && matches!(b.data.mode, VarMode::ShaderIn | VarMode::ShaderOut)
        && a.name() != b.name();
    a.is_interface_instance() == b.is_interface_instance() && !named_apart
}

/// Reads the layout qualifiers. Behind an error the rest of the layout does not matter.
fn stage_info(shader: &Shader, log: &mut Log) -> StageInfo {
    let is_declared = |primitive: i32| primitive >= 0 && primitive != PRIM_UNKNOWN;
    match shader.info {
        StageInfo::TessCtrl { vertices_out } => {
            if vertices_out <= 0 {
                log.error(
                    "tessellation control shader didn't declare vertices out layout qualifier\n",
                );
            }
            StageInfo::TessCtrl {
                vertices_out: vertices_out.max(0),
            }
        }
        StageInfo::TessEval {
            primitive_mode,
            spacing,
            vertex_order,
            point_mode,
        } => {
            if !is_declared(primitive_mode) {
                log.error("tessellation evaluation shader didn't declare input primitive modes.\n");
            }
            StageInfo::TessEval {
                primitive_mode,
                spacing: if spacing <= TessSpacing::Unspecified as i32 {
                    TessSpacing::Equal as i32
                } else {
                    spacing
                },
                vertex_order: if vertex_order <= 0 {
                    gl::CCW as i32
                } else {
                    vertex_order
                },
                point_mode: point_mode.max(0),
            }
        }
        StageInfo::Geometry {
            vertices_out,
            invocations,
            input_type,
            output_type,
        } => {
            // Older versions have geometry shaders only through extensions.
            if shader.version < 150 {
                return StageInfo::Geometry {
                    vertices_out: 0,
                    invocations: 0,
                    input_type: gl::POINTS as i32,
                    output_type: gl::POINTS as i32,
                };
            }
            let missing = if !is_declared(input_type) {
                Some("primitive input type")
            } else if !is_declared(output_type) {
                Some("primitive output type")
            } else {
                (vertices_out < 0).then_some("max_vertices")
            };
            if let Some(missing) = missing {
                log.error(&format!("geometry shader didn't declare {missing}\n"));
            }
            StageInfo::Geometry {
                vertices_out: vertices_out.max(0),
                invocations: invocations.max(1),
                input_type,
                output_type,
            }
        }
        StageInfo::Compute {
            local_size,
            local_size_variable,
        } => {
            let local_size_variable = local_size[0] == 0 && local_size_variable;
            if local_size[0] == 0 && !local_size_variable {
                log.error("compute shader must contain a fixed or a variable local group size\n");
            }
            StageInfo::Compute {
                local_size,
                local_size_variable,
            }
        }
        StageInfo::None => StageInfo::None,
    }
}

#[doc(alias = "link_xfb_stride_layout_qualifiers")]
fn check_xfb_strides(shader: &Shader, log: &mut Log) {
    for stride in shader.transform_feedback_buffer_stride {
        if stride % 4 != 0 {
            log.error(&format!(
                "invalid qualifier xfb_stride={} must be a multiple of 4 or if its applied to a \
                 type that is or contains a double a multiple of 8.",
                stride as i32
            ));
            return;
        }
        if stride / 4 > MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS {
            log.error("The MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS limit has been exceeded.");
            return;
        }
    }
}

/// Moves global statements, which come from initializers, and their temporary variables to the
/// start of `main`.
#[doc(alias = "move_non_declarations")]
fn move_into_main(ir: &mut Ir, main: SigId) {
    let start = ir.new_list();
    for node in ir.nodes(ir.body) {
        let stays = match ir[node] {
            Inst::Function(_) => true,
            Inst::Variable(var) => ir[var].data.mode != VarMode::Temporary,
            _ => false,
        };
        if !stays {
            ir.remove(node);
            ir.push_tail(start, node);
        }
    }
    ir.prepend_list(ir[main].body, start);
}

/// `None` if there is a call of a function without a body.
fn link_function_calls(ir: &mut Ir, log: &mut Log) -> Option<()> {
    let body = ir.body;
    let flow = visit_list_mut(&mut LinkCalls { log }, ir, body);
    (flow != Flow::Stop).then_some(())
}

#[doc(alias = "call_link_visitor")]
struct LinkCalls<'a> {
    log: &'a mut Log,
}

impl VisitorMut for LinkCalls<'_> {
    fn enter(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Call(call) = inst {
            let callee = &ir[call.callee];
            if !callee.is_defined && callee.intrinsic == Intrinsic::Invalid {
                self.log.error(&format!(
                    "unresolved reference to function `{}'\n",
                    ir.function_name(call.callee)
                ));
                return Flow::Stop;
            }
        }
        Flow::Continue
    }

    /// An array that is an argument is used as far as the parameter.
    fn leave(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Call(call) = inst {
            for (i, arg) in call.args.iter().enumerate() {
                let Some(&formal) = ir[call.callee].parameters.get(i) else {
                    break;
                };
                if ir[formal].ty.is_array()
                    && let Some(var) = arg.as_var()
                    && ir[var].ty.is_array()
                {
                    let access = ir[formal].data.max_array_access;
                    let data = &mut ir[var].data;
                    data.max_array_access = data.max_array_access.max(access);
                }
            }
        }
        Flow::Continue
    }
}
