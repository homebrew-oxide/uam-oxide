// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::Ir;
use uam_link::Program;
use uam_opt::*;
use uam_types::context::options::{EMIT_NO_INDIRECT_OUTPUT, MAX_IF_DEPTH};

/// Replaces what TGSI does not have and optimizes the shader until nothing changes any more.
///
/// `after` is called with the name of each pass, to look at the result.
#[doc(alias = "st_link_shader")]
pub fn lower(program: &mut Program, after: &mut dyn FnMut(&str, &mut Ir)) {
    let stage = program.stage;
    let ir = &mut program.ir;
    if EMIT_NO_INDIRECT_OUTPUT[stage as usize] {
        lower_variable_index_to_cond_assign(ir);
    }
    lower_64bit_integer_instructions(ir);
    after("lower_64bit_integer_instructions", ir);
    lower_packing_builtins(ir);
    after("lower_packing_builtins", ir);
    do_mat_op_to_vec(ir);
    after("do_mat_op_to_vec", ir);
    lower_blend_equation_advanced(ir, program.blend_support);
    lower_instructions(ir, Lower::Missing);
    after("lower_instructions", ir);
    do_vec_index_to_cond_assign(ir);
    lower_vector_insert(ir, true);
    lower_quadop_vector(ir);
    after("lower_quadop_vector", ir);
    lower_noise(ir);
    after("lower_noise", ir);

    loop {
        let mut progress = do_common_optimization_with(ir, true, true, stage, after);
        progress |= lower_if_to_cond_assign(ir, stage, MAX_IF_DEPTH);
        if !progress {
            break;
        }
    }
    // The optimizations can make new ones.
    do_vec_index_to_cond_assign(ir);
    after("lowered", ir);
    lower_output_reads(ir, stage);
}
