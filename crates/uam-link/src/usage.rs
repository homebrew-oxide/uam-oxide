// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Checks which outputs a shader writes.

use uam_ir::visit::{Flow, Visitor, visit_list};
use uam_ir::{Inst, Ir, NodeId, Rvalue, VarMode};
use uam_types::Stage;
use uam_types::context::MAX_CLIP_PLANES;

use crate::{Log, Program, global};

/// Looks for assignments to variables with these names.
#[doc(alias = "find_assignment_visitor")]
struct FindAssignments<'a, const N: usize> {
    names: [&'a str; N],
    found: [bool; N],
}

impl<const N: usize> FindAssignments<'_, N> {
    fn assigned(&mut self, ir: &Ir, value: &Rvalue) {
        if let Some(var) = value.variable_referenced()
            && let Some(i) = self.names.iter().position(|&n| n == ir[var].name())
        {
            self.found[i] = true;
        }
    }
}

impl<const N: usize> Visitor for FindAssignments<'_, N> {
    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match &ir[node] {
            Inst::Assign(assign) => self.assigned(ir, &assign.lhs),
            Inst::Call(call) => {
                for (&formal, actual) in ir[call.callee].parameters.iter().zip(&call.args) {
                    let mode = ir[formal].data.mode;
                    if matches!(mode, VarMode::FunctionOut | VarMode::FunctionInout) {
                        self.assigned(ir, actual);
                    }
                }
                if let Some(result) = &call.return_deref {
                    self.assigned(ir, result);
                }
            }
            _ => return Flow::Continue,
        }
        Flow::Skip
    }
}

fn find_assignments<const N: usize>(ir: &Ir, names: [&str; N]) -> [bool; N] {
    let mut find = FindAssignments {
        names,
        found: [false; N],
    };
    visit_list(&mut find, ir, ir.body);
    find.found
}

#[doc(alias = "validate_vertex_shader_executable")]
#[doc(alias = "validate_tess_eval_shader_executable")]
#[doc(alias = "validate_geometry_shader_executable")]
#[doc(alias = "validate_fragment_shader_executable")]
pub(crate) fn check_outputs(program: &mut Program, log: &mut Log) {
    match program.stage {
        Stage::Vertex => {
            let needs_position = program.version < if program.is_es { 300 } else { 140 };
            if needs_position && find_assignments(&program.ir, ["gl_Position"]) == [false] {
                if program.is_es {
                    log.warning(
                        "vertex shader does not write to `gl_Position'. \
                         Its value is undefined. \n",
                    );
                } else {
                    log.error("vertex shader does not write to `gl_Position'. \n");
                }
                return;
            }
            check_clip_cull(program, log);
        }
        Stage::TessEval | Stage::Geometry => check_clip_cull(program, log),
        Stage::Fragment => {
            if find_assignments(&program.ir, ["gl_FragColor", "gl_FragData"]) == [true, true] {
                log.error("fragment shader writes to both `gl_FragColor' and `gl_FragData'\n");
            }
        }
        Stage::TessCtrl | Stage::Compute => {}
    }
}

#[doc(alias = "analyze_clip_cull_usage")]
fn check_clip_cull(program: &mut Program, log: &mut Log) {
    if program.version < if program.is_es { 300 } else { 130 } {
        return;
    }
    let ir = &program.ir;
    let names = ["gl_ClipDistance", "gl_CullDistance", "gl_ClipVertex"];
    let [clip, cull, vertex] = find_assignments(ir, names);
    let stage = program.stage.name();
    if !program.is_es && vertex {
        for (name, found) in names.into_iter().zip([clip, cull]) {
            if found {
                log.error(&format!(
                    "{stage} shader writes to both `gl_ClipVertex' and `{name}'\n"
                ));
                return;
            }
        }
    }
    let size = |name| global(ir, name).map_or(0, |var| ir[var].ty.length);
    let clip = if clip { size("gl_ClipDistance") } else { 0 };
    let cull = if cull { size("gl_CullDistance") } else { 0 };
    program.clip_distance_array_size = clip;
    program.cull_distance_array_size = cull;
    if clip.wrapping_add(cull) > MAX_CLIP_PLANES {
        log.error(&format!(
            "{stage} shader: the combined size of 'gl_ClipDistance' and 'gl_CullDistance' size \
             cannot be larger than gl_MaxCombinedClipAndCullDistances ({MAX_CLIP_PLANES})"
        ));
    }
}
