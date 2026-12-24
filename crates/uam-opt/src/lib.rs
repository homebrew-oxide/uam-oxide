// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Optimization and lowering of the GLSL IR.
//!
//! Each pass is one function that works on the global instructions of an [`Ir`](uam_ir::Ir) and has
//! the name that it has in the original. The result tells whether the pass changed something. It
//! decides how often loops around the passes run, so it is a part of the behavior.

mod algebraic;
mod array_splitting;
mod blend;
mod blocks;
mod branches;
mod buffer_access;
mod builtin_variables;
mod changes;
mod common;
mod const_arrays;
mod constant_folding;
mod constant_propagation;
mod constant_variable;
mod copy_propagation;
mod dead_code;
mod dead_functions;
mod discard_flow;
mod distance;
mod if_to_cond_assign;
mod inline;
mod instructions;
mod int64;
mod invariance;
mod loop_analysis;
mod loop_unroll;
mod lower_jumps;
mod matrix;
mod minmax;
mod neg_to_sub;
mod output_reads;
mod packing;
mod quadop_vector;
mod rebalance;
mod redundant_jumps;
mod shared_memory;
mod structure_splitting;
mod subroutine;
mod swizzle;
mod tree_grafting;
mod variable_index;
mod vec_index;
mod vector_insert;

pub use algebraic::do_algebraic;
pub use array_splitting::optimize_split_arrays;
pub use blend::lower_blend_equation_advanced;
pub use blocks::lower_ubo_reference;
pub use branches::{do_if_simplification, opt_conditional_discard, opt_flatten_nested_if_blocks};
pub use builtin_variables::{optimize_dead_builtin_variables, optimize_shader};
pub use common::{do_common_optimization, do_common_optimization_with};
pub use const_arrays::lower_const_arrays_to_uniforms;
pub use constant_folding::do_constant_folding;
pub use constant_propagation::do_constant_propagation;
pub use constant_variable::{do_constant_variable, do_constant_variable_unlinked};
pub use copy_propagation::do_copy_propagation_elements;
pub use dead_code::{do_dead_code, do_dead_code_local, do_dead_code_unlinked};
pub use dead_functions::do_dead_functions;
pub use discard_flow::lower_discard_flow;
pub use distance::lower_clip_cull_distance;
pub use if_to_cond_assign::lower_if_to_cond_assign;
pub use inline::do_function_inlining;
pub use instructions::{Lower, lower_instructions};
pub use int64::lower_64bit_integer_instructions;
pub use invariance::propagate_invariance;
pub use lower_jumps::do_lower_jumps;
pub use matrix::do_mat_op_to_vec;
pub use minmax::do_minmax_prune;
pub use neg_to_sub::add_neg_to_sub;
pub use output_reads::lower_output_reads;
pub use packing::lower_packing_builtins;
pub use quadop_vector::{lower_noise, lower_quadop_vector};
pub use rebalance::do_rebalance_tree;
pub use redundant_jumps::optimize_redundant_jumps;
pub use shared_memory::lower_shared_reference;
pub use structure_splitting::do_structure_splitting;
pub use subroutine::lower_subroutine;
pub use swizzle::{do_vec_index_to_swizzle, optimize_swizzles};
pub use tree_grafting::do_tree_grafting;
pub use variable_index::lower_variable_index_to_cond_assign;
pub use vec_index::{do_vec_index_to_cond_assign, lower_vector_derefs};
pub use vector_insert::lower_vector_insert;
