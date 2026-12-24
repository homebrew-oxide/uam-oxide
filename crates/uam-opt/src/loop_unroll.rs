// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, Visitor, VisitorMut, visit_list, visit_list_mut};
use uam_ir::{Inst, Ir, List, NodeId, Rvalue, VarMode};
use uam_types::context::options::MAX_UNROLL_ITERATIONS;

use crate::loop_analysis::{LoopVariables, ends_with_break};

/// Replaces loops that run a known number of times by copies of their body.
/// `no_indirect_output` tells whether outputs need an index that is known.
pub fn unroll_loops(
    ir: &mut Ir,
    loops: HashMap<NodeId, LoopVariables>,
    no_indirect_output: bool,
) -> bool {
    let mut v = Unroll {
        loops,
        no_indirect_output,
        progress: false,
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct Unroll {
    loops: HashMap<NodeId, LoopVariables>,
    no_indirect_output: bool,
    progress: bool,
}

/// What decides whether a loop is worth it.
#[doc(alias = "loop_unroll_count")]
struct Count<'a> {
    state: &'a LoopVariables,
    iterations: i32,
    no_indirect_output: bool,
    nodes: i64,
    unsupported_variable_indexing: bool,
    /// Whether an array has as many elements as the loop has rounds, and the counter is its index.
    indexed_with_exact_iterations: bool,
    nested_loop: bool,
}

impl Visitor for Count<'_> {
    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match ir[node] {
            Inst::Assign(_) => self.nodes += 1,
            Inst::Loop(_) => self.nested_loop = true,
            _ => {}
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        match value {
            Rvalue::Expr(_) => self.nodes += 1,
            Rvalue::Index(i)
                if (i.array.ty().is_array() || i.array.ty().is_matrix())
                    && i.index.as_constant().is_none() =>
            {
                let counter = i.index.variable_referenced();
                if let Some(array) = i.array.variable_referenced()
                    && counter.is_some_and(|var| self.state.is_induction_var(var))
                {
                    let array = &ir[array];
                    if array.ty.length as i32 == self.iterations {
                        self.indexed_with_exact_iterations = true;
                    }
                    if array.data.mode == VarMode::ShaderOut && self.no_indirect_output {
                        self.unsupported_variable_indexing = true;
                    }
                }
            }
            _ => {}
        }
        Flow::Continue
    }
}

/// Whether there is something in front of the `break` at the end of a list.
fn has_more_than_break(ir: &Ir, list: List) -> bool {
    ir.first(list) != ir.last(list)
}

/// Moves everything behind an `if` into one of its branches.
#[doc(alias = "splice_post_if_instructions")]
fn move_rest(ir: &mut Ir, node: NodeId, branch: List) {
    if let Some(next) = ir.next(node) {
        ir.move_tail(next, branch);
    }
}

/// The two branches of an `if`.
fn branches(ir: &Ir, node: NodeId) -> Option<[List; 2]> {
    match ir[node] {
        Inst::If(_, then, otherwise) => Some([then, otherwise]),
        _ => None,
    }
}

/// Removes the `break` from the end of a branch of an `if`. What follows the `if` moves to the
/// other branch. Returns whether the loop goes on in the first branch.
fn open_terminator(ir: &mut Ir, node: NodeId) -> bool {
    let Some([then, otherwise]) = branches(ir, node) else {
        return false;
    };
    let continue_from_then = !ends_with_break(ir, then);
    let (exit, rest) = if continue_from_then {
        (otherwise, then)
    } else {
        (then, otherwise)
    };
    move_rest(ir, node, rest);
    if let Some(last) = ir.last(exit) {
        ir.remove(last);
    }
    continue_from_then
}

impl Unroll {
    fn simple_unroll(
        &mut self,
        ir: &mut Ir,
        node: NodeId,
        body: List,
        limiting: Option<NodeId>,
        mut iterations: i32,
    ) {
        let Some(first) = ir.first(body) else {
            ir.remove(node);
            return;
        };
        let mut exit_branch_has_instructions = false;
        if let Some(limit) = limiting
            && let Some([then, otherwise]) = branches(ir, limit)
        {
            let exit = if ends_with_break(ir, then) {
                then
            } else {
                otherwise
            };
            exit_branch_has_instructions = has_more_than_break(ir, exit);
            open_terminator(ir, limit);
        }
        // The part in front of the exit runs once more. This also counts one more for a loop
        // without a limit that starts with an `if`, like the original.
        let first_if = Some(first).filter(|&first| matches!(ir[first], Inst::If(..)));
        if limiting != first_if || exit_branch_has_instructions {
            iterations += 1;
        }
        for _ in 0..iterations {
            if ir.is_too_large() {
                break;
            }
            let copy = ir.clone_list(body);
            ir.insert_list_before(node, copy);
        }
        ir.remove(node);
        self.progress = true;
    }

    /// Unrolls a loop with two exits. Each round stands in the branches that go on of the round
    /// before.
    fn complex_unroll(
        &mut self,
        ir: &mut Ir,
        node: NodeId,
        body: List,
        iterations: i32,
        continue_from_then: [bool; 2],
    ) {
        let mut to_replace = node;
        for _ in 0..iterations {
            if ir.is_too_large() {
                break;
            }
            let copy = ir.clone_list(body);
            let mut inner = Some(copy);
            for from_then in continue_from_then {
                inner = inner
                    .and_then(|list| ir.last(list))
                    .and_then(|last| branches(ir, last))
                    .map(|lists| lists[usize::from(!from_then)]);
            }
            let Some(inner) = inner else {
                return;
            };
            ir.insert_list_before(to_replace, copy);
            ir.remove(to_replace);
            to_replace = ir.emit(inner, Inst::Continue);
        }
        ir.remove(to_replace);
        self.progress = true;
    }

    fn unroll(&mut self, ir: &mut Ir, node: NodeId, body: List, state: &mut LoopVariables) {
        let limiting = state.limiting_terminator;
        if limiting.is_some_and(|limiting| limiting.iterations == 0) {
            ir.remove(node);
            self.progress = true;
            return;
        }
        // The loop never gets to the exits that would come later.
        let limiting_node = limiting.map(|limiting| limiting.node);
        state.terminators.retain(|terminator| {
            if terminator.iterations < 0 || Some(terminator.node) == limiting_node {
                return true;
            }
            if let Some([then, otherwise]) = branches(ir, terminator.node) {
                let stays = if ends_with_break(ir, then) {
                    otherwise
                } else {
                    then
                };
                let copy = ir.clone_list(stays);
                ir.insert_list_before(terminator.node, copy);
                ir.remove(terminator.node);
                state.num_loop_jumps = state.num_loop_jumps.saturating_sub(1);
                self.progress = true;
            }
            false
        });

        let last_break = ir.last(body).filter(|_| ends_with_break(ir, body));
        let Some(limiting) = limiting else {
            if state.num_loop_jumps == 1
                && let Some(last) = last_break
            {
                ir.remove(last);
                self.simple_unroll(ir, node, body, None, 1);
            }
            return;
        };
        let iterations = limiting.iterations;
        if iterations > MAX_UNROLL_ITERATIONS as i32 {
            return;
        }
        let mut count = Count {
            state,
            iterations,
            no_indirect_output: self.no_indirect_output,
            nodes: 0,
            unsupported_variable_indexing: false,
            indexed_with_exact_iterations: false,
            nested_loop: false,
        };
        visit_list(&mut count, ir, body);
        let too_large = count.nested_loop
            || count.nodes * i64::from(iterations) > i64::from(MAX_UNROLL_ITERATIONS) * 5;
        if too_large && !count.unsupported_variable_indexing && !count.indexed_with_exact_iterations
        {
            return;
        }
        match state.num_loop_jumps {
            1 => self.simple_unroll(ir, node, body, Some(limiting.node), iterations),
            2 => {
                if let Some(last) = last_break {
                    ir.remove(last);
                    self.simple_unroll(ir, node, body, Some(limiting.node), 1);
                } else if let [first, second] = *state.terminators {
                    let starts_with_limit = ir.first(body) == Some(limiting.node);
                    let first_from_then = open_terminator(ir, first.node);
                    let second_from_then = open_terminator(ir, second.node);
                    // The original looks at the limiting terminator behind the change, in the
                    // branch where the first one exits.
                    let exit = branches(ir, limiting.node)
                        .map(|lists| lists[usize::from(first_from_then)]);
                    let has_instructions = exit.is_some_and(|list| has_more_than_break(ir, list));
                    let extra = !starts_with_limit || has_instructions;
                    self.complex_unroll(
                        ir,
                        node,
                        body,
                        iterations + i32::from(extra),
                        [first_from_then, second_from_then],
                    );
                }
            }
            _ => {}
        }
    }
}

impl VisitorMut for Unroll {
    fn enter_value(&mut self, _: &mut Ir, _: &mut Rvalue, _: At) -> Flow {
        Flow::Skip
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Loop(body) = *inst
            && let Some(mut state) = self.loops.remove(&node)
        {
            self.unroll(ir, node, body, &mut state);
        }
        Flow::Continue
    }
}
