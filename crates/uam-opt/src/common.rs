// SPDX-License-Identifier: MIT
// Copyright (C) 2008, 2009 Intel Corporation

use uam_ir::Ir;
use uam_types::Stage;
use uam_types::context::options::EMIT_NO_INDIRECT_OUTPUT;

use crate::loop_analysis::analyze_loop_variables;
use crate::loop_unroll::unroll_loops;
use crate::*;

/// Runs all optimizations once. Callers repeat this until it returns `false`.
///
/// `linked` tells whether the shader is a whole program, `uniform_locations_assigned` whether
/// uniforms that are not used have to stay.
pub fn do_common_optimization(
    ir: &mut Ir,
    linked: bool,
    uniform_locations_assigned: bool,
    stage: Stage,
) -> bool {
    do_common_optimization_with(
        ir,
        linked,
        uniform_locations_assigned,
        stage,
        &mut |_, _| {},
    )
}

/// Like [`do_common_optimization`] and calls `after` with the name of each pass that changed
/// something, to look at the result.
pub fn do_common_optimization_with(
    ir: &mut Ir,
    linked: bool,
    uniform_locations_assigned: bool,
    stage: Stage,
    after: &mut dyn FnMut(&str, &mut Ir),
) -> bool {
    let mut progress = false;
    macro_rules! pass {
        ($name:ident $(, $arg:expr)*) => {
            if ir.is_too_large() {
                return false;
            }
            if $name(ir $(, $arg)*) {
                progress = true;
                after(stringify!($name), ir);
            }
        };
    }

    pass!(lower_instructions, Lower::Subtraction);
    if linked {
        pass!(do_function_inlining);
        pass!(do_dead_functions);
        pass!(do_structure_splitting);
    }
    propagate_invariance(ir);
    pass!(do_if_simplification);
    pass!(opt_flatten_nested_if_blocks);
    pass!(opt_conditional_discard);
    pass!(do_copy_propagation_elements);
    if linked {
        pass!(do_dead_code, uniform_locations_assigned);
    } else {
        pass!(do_dead_code_unlinked);
    }
    pass!(do_dead_code_local);
    pass!(do_tree_grafting);
    pass!(do_constant_propagation);
    if linked {
        pass!(do_constant_variable);
    } else {
        pass!(do_constant_variable_unlinked);
    }
    pass!(do_constant_folding);
    pass!(do_minmax_prune);
    pass!(do_rebalance_tree);
    pass!(do_algebraic);
    pass!(do_lower_jumps);
    pass!(do_vec_index_to_swizzle);
    pass!(lower_vector_insert, false);
    pass!(optimize_swizzles);
    pass!(optimize_split_arrays, linked);
    pass!(optimize_redundant_jumps);

    let loops = analyze_loop_variables(ir);
    if !loops.is_empty() {
        // The original does not count this as progress.
        let mut unrolled = unroll_loops(ir, loops, EMIT_NO_INDIRECT_OUTPUT[stage as usize]);
        while unrolled && !ir.is_too_large() {
            unrolled = do_constant_propagation(ir);
            unrolled |= do_if_simplification(ir);
            unrolled |= do_lower_jumps(ir);
        }
        after("unroll_loops", ir);
    }
    progress
}
