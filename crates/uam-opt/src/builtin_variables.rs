// SPDX-License-Identifier: MIT
// Copyright (C) 2014 Intel Corporation

use uam_ir::{Declared, Inst, Ir, VarMode};
use uam_types::Stage;

/// Runs all optimizations for a shader that is not linked and removes built-in variables that it
/// does not use.
#[doc(alias = "opt_shader_and_create_symbol_table")]
pub fn optimize_shader(ir: &mut Ir, stage: Stage) {
    while crate::do_common_optimization(ir, false, false, stage) {}
    // The other end of the inputs and outputs of other stages is not known here.
    let other = match stage {
        Stage::Vertex => Some(VarMode::ShaderIn),
        Stage::Fragment => Some(VarMode::ShaderOut),
        _ => None,
    };
    optimize_dead_builtin_variables(ir, other);
}

/// Removes built-in variables that are not used and have a mode that nothing outside of the shader
/// depends on. `other` is one more of these modes.
pub fn optimize_dead_builtin_variables(ir: &mut Ir, other: Option<VarMode>) {
    for node in ir.nodes(ir.body) {
        let Inst::Variable(var) = ir[node] else {
            continue;
        };
        let var = &ir[var];
        let mode = var.data.mode;
        let is_other = Some(mode) == other;
        if var.data.used
            || !(is_other
                || matches!(
                    mode,
                    VarMode::Uniform | VarMode::Auto | VarMode::SystemValue
                ))
        {
            continue;
        }
        // Variables that the shader declares itself can be checked against other shaders.
        if (is_other || mode == VarMode::SystemValue)
            && var.data.how_declared != Declared::Implicitly
        {
            continue;
        }
        // Another shader may use what these were made from.
        let name = var.name();
        if !name.starts_with("gl_")
            || matches!(name, "gl_ModelViewProjectionMatrix" | "gl_Vertex")
            || name.contains("Transpose")
        {
            continue;
        }
        ir.remove(node);
    }
}
