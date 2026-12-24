// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::build::{logic_not, unop};
use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Assign, Constant, Inst, Ir, List, NodeId, Op, Rvalue, VarId};
use uam_types::{BaseType, Type};

/// A variable that is used in a loop.
#[doc(alias = "loop_variable")]
#[derive(Default)]
pub struct LoopVariable {
    read_before_write: bool,
    /// Whether the first assignment uses only things that stay the same in the loop.
    rhs_clean: bool,
    conditional_or_nested_assignment: bool,
    first_assignment: Option<NodeId>,
    num_assignments: u32,
    /// What is added in each round.
    increment: Option<Rvalue>,
}

/// An `if` in a loop with a `break` at the end of a branch.
#[doc(alias = "loop_terminator")]
#[derive(Clone, Copy)]
pub struct Terminator {
    pub node: NodeId,
    /// In which round the loop ends here, negative if that is not known.
    pub iterations: i32,
    continue_from_then: bool,
}

/// What is known about one loop.
#[doc(alias = "loop_variable_state")]
#[derive(Default)]
pub struct LoopVariables {
    variables: HashMap<VarId, LoopVariable>,
    pub terminators: Vec<Terminator>,
    /// The terminator that ends the loop first.
    pub limiting_terminator: Option<Terminator>,
    pub num_loop_jumps: u32,
    contains_calls: bool,
}

impl LoopVariables {
    pub fn is_induction_var(&self, var: VarId) -> bool {
        self.variables
            .get(&var)
            .is_some_and(|v| v.increment.is_some())
    }

    fn is_loop_constant(&self, ir: &Ir, var: VarId) -> bool {
        self.variables
            .get(&var)
            .is_some_and(|v| v.is_loop_constant(ir, var))
    }
}

impl LoopVariable {
    fn is_loop_constant(&self, ir: &Ir, var: VarId) -> bool {
        self.num_assignments == 0
            || self.num_assignments == 1
                && !self.conditional_or_nested_assignment
                && !self.read_before_write
                && self.rhs_clean
            || ir[var].data.read_only
    }

    fn record_reference(&mut self, in_assignee: bool, nested: bool, current: Option<NodeId>) {
        if in_assignee {
            self.conditional_or_nested_assignment |= nested;
            if self.first_assignment.is_none() {
                self.first_assignment = current;
            }
            self.num_assignments += 1;
        } else if self.first_assignment == current {
            self.read_before_write = true;
        }
    }
}

/// Finds out how often each loop runs and which variables count. The loops are named by their
/// nodes.
pub fn analyze_loop_variables(ir: &Ir) -> HashMap<NodeId, LoopVariables> {
    let mut v = Analysis::default();
    visit_list(&mut v, ir, ir.body);
    v.loops
}

#[derive(Default)]
struct Analysis {
    loops: HashMap<NodeId, LoopVariables>,
    /// The loops around the current instruction, the innermost one last.
    state: Vec<LoopVariables>,
    if_depth: u32,
    current_assignment: Option<NodeId>,
}

impl Visitor for Analysis {
    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match &ir[node] {
            Inst::Loop(_) => self.state.push(LoopVariables::default()),
            _ if self.state.is_empty() => {
                if let Inst::Assign(_) | Inst::Call(_) = ir[node] {
                    return Flow::Skip;
                }
            }
            Inst::Break | Inst::Continue => {
                if let Some(innermost) = self.state.last_mut() {
                    innermost.num_loop_jumps += 1;
                }
            }
            Inst::Call(_) => {
                for state in &mut self.state {
                    state.contains_calls = true;
                }
                return Flow::Skip;
            }
            Inst::If(..) => self.if_depth += 1,
            Inst::Assign(_) => self.current_assignment = Some(node),
            _ => {}
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        let Some(var) = value.as_var() else {
            return Flow::Continue;
        };
        let current = self.current_assignment;
        let is_conditional = self.if_depth > 0
            || at.in_assignee
                && matches!(&ir[at.node], Inst::Assign(assign) if assign.condition.is_some());
        for (depth, state) in self.state.iter_mut().rev().enumerate() {
            let variable = state.variables.entry(var).or_insert_with(|| LoopVariable {
                read_before_write: !at.in_assignee,
                ..LoopVariable::default()
            });
            variable.record_reference(at.in_assignee, depth > 0 || is_conditional, current);
        }
        Flow::Continue
    }

    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match ir[node] {
            Inst::Loop(body) => {
                if let Some(mut state) = self.state.pop() {
                    if !state.contains_calls {
                        state.classify(ir);
                        state.find_terminators(ir, node, body);
                    }
                    self.loops.insert(node, state);
                }
            }
            Inst::If(..) if !self.state.is_empty() => self.if_depth -= 1,
            Inst::Assign(_) => self.current_assignment = None,
            _ => {}
        }
        Flow::Continue
    }
}

fn assignment(ir: &Ir, node: NodeId) -> Option<&Assign> {
    match &ir[node] {
        Inst::Assign(assign) => Some(assign),
        _ => None,
    }
}

impl LoopVariables {
    /// Finds the variables that stay the same in the loop and the ones that count.
    fn classify(&mut self, ir: &Ir) {
        let mut others: Vec<_> = self
            .variables
            .iter()
            .filter(|(var, v)| {
                !v.is_loop_constant(ir, **var)
                    && v.num_assignments == 1
                    && !v.conditional_or_nested_assignment
            })
            .filter_map(|(&var, v)| Some((var, assignment(ir, v.first_assignment?)?)))
            .collect();
        loop {
            let mut progress = false;
            others.retain(|&(var, assign)| {
                let is_clean = !assign.rhs.any(&mut |value| {
                    value
                        .as_var()
                        .is_some_and(|used| !self.is_loop_constant(ir, used))
                });
                if is_clean && let Some(v) = self.variables.get_mut(&var) {
                    v.rhs_clean = true;
                    if v.is_loop_constant(ir, var) {
                        progress = true;
                        return false;
                    }
                }
                true
            });
            if !progress {
                break;
            }
        }
        for (var, assign) in others {
            let increment = self.increment(ir, assign);
            if let Some(v) = self.variables.get_mut(&var) {
                v.increment = increment;
            }
        }
    }

    /// The amount if the assignment adds something to the variable that stays the same in the loop.
    #[doc(alias = "get_basic_induction_increment")]
    fn increment(&self, ir: &Ir, assign: &Assign) -> Option<Rvalue> {
        let rhs = assign
            .rhs
            .as_expr()
            .filter(|e| matches!(e.op, Op::Add | Op::Sub))?;
        let var = assign.lhs.variable_referenced();
        let [is_first, is_second] = [0, 1].map(|i| rhs.operands[i].variable_referenced() == var);
        if !is_first && !is_second || is_second && rhs.op == Op::Sub {
            return None;
        }
        let increment = &rhs.operands[usize::from(is_first)];
        if increment.as_constant().is_none()
            && !self.is_loop_constant(ir, increment.variable_referenced()?)
        {
            return None;
        }
        Some(if rhs.op == Op::Sub {
            unop(Op::Neg, ir.copy_value(increment))
        } else {
            increment.clone()
        })
    }

    fn find_terminators(&mut self, ir: &Ir, node: NodeId, body: List) {
        for if_node in ir.iter(body) {
            let Inst::If(condition, then, otherwise) = &ir[if_node] else {
                continue;
            };
            let continue_from_then = ends_with_break(ir, *otherwise);
            if !ends_with_break(ir, *then) && !continue_from_then {
                continue;
            }
            let mut terminator = Terminator {
                node: if_node,
                iterations: -1,
                continue_from_then,
            };
            if let Some(iterations) = self.iterations(ir, node, body, condition, terminator) {
                terminator.iterations = iterations;
                if iterations >= 0
                    && self
                        .limiting_terminator
                        .is_none_or(|limiting| iterations < limiting.iterations)
                {
                    self.limiting_terminator = Some(terminator);
                }
            }
            self.terminators.push(terminator);
        }
    }

    /// How often the loop runs until a terminator that compares a counter with a constant ends it.
    fn iterations(
        &self,
        ir: &Ir,
        node: NodeId,
        body: List,
        condition: &Rvalue,
        terminator: Terminator,
    ) -> Option<i32> {
        let comparison = condition
            .as_expr()
            .filter(|e| matches!(e.op, Op::Less | Op::Gequal))?;
        let [a, b] = [&comparison.operands[0], &comparison.operands[1]];
        let swap = b.as_constant().is_none();
        let (counter, limit) = if swap { (b, a) } else { (a, b) };
        limit.as_constant()?;
        let var = counter.as_var()?;
        let increment = self.variables.get(&var)?.increment.as_ref()?;
        let iterations = find_initial_value(ir, node, var)
            .and_then(|from| {
                let compare = |value: Rvalue| {
                    let operands = if swap {
                        vec![limit.clone(), value]
                    } else {
                        vec![value, limit.clone()]
                    };
                    let result = Rvalue::expr(comparison.op, Type::BOOL, operands);
                    if terminator.continue_from_then {
                        logic_not(result)
                    } else {
                        result
                    }
                };
                calculate_iterations(ir, from, limit, increment, compare)
            })
            .unwrap_or(-1);
        let is_early = is_incremented_before(ir, body, var, terminator.node);
        Some(iterations - i32::from(is_early))
    }
}

pub fn ends_with_break(ir: &Ir, list: List) -> bool {
    ir.last(list)
        .is_some_and(|last| matches!(ir[last], Inst::Break))
}

/// The value that is written to a variable in front of a loop.
fn find_initial_value(ir: &Ir, node: NodeId, var: VarId) -> Option<&Rvalue> {
    let mut at = node;
    while let Some(prev) = ir.prev(at) {
        match &ir[prev] {
            Inst::Assign(assign) if assign.lhs.whole_variable() == Some(var) => {
                return assign.condition.is_none().then_some(&assign.rhs);
            }
            Inst::Call(_)
            | Inst::Loop(_)
            | Inst::Break
            | Inst::Continue
            | Inst::Return(_)
            | Inst::If(..)
            | Inst::Function(_) => return None,
            _ => at = prev,
        }
    }
    None
}

/// The first round in which `compare` is true for the counter.
fn calculate_iterations(
    ir: &Ir,
    from: &Rvalue,
    to: &Rvalue,
    increment: &Rvalue,
    compare: impl Fn(Rvalue) -> Rvalue,
) -> Option<i32> {
    let difference = Rvalue::expr(Op::Sub, from.ty(), vec![to.clone(), from.clone()]);
    let quotient = Rvalue::expr(Op::Div, from.ty(), vec![difference, increment.clone()]);
    let quotient = quotient.evaluate(ir)?;
    let guess = quotient.to_i32(0);
    // The division rounds, so the right number may be one off.
    [-1, 0, 1].into_iter().find_map(|bias| {
        let iterations = guess.wrapping_add(bias);
        let count: Constant = match increment.ty().base {
            BaseType::Int => iterations.into(),
            BaseType::Uint => (iterations as u32).into(),
            BaseType::Float => (iterations as f32).into(),
            BaseType::Double => f64::from(iterations).into(),
            _ => return None,
        };
        let ty = increment.ty();
        let sum = Rvalue::expr(Op::Mul, ty, vec![count.into(), increment.clone()]);
        let value = Rvalue::expr(Op::Add, ty, vec![sum, from.clone()]);
        let is_over = compare(value).evaluate(ir)?.to_bool(0);
        is_over.then_some(iterations)
    })
}

#[doc(alias = "incremented_before_terminator")]
fn is_incremented_before(ir: &Ir, body: List, var: VarId, terminator: NodeId) -> bool {
    ir.iter(body)
        .take_while(|&node| node != terminator)
        .any(|node| {
            assignment(ir, node).is_some_and(|assign| assign.lhs.whole_variable() == Some(var))
        })
}
