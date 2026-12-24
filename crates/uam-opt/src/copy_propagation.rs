// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::{HashMap, HashSet};

use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_value, visit_list_mut, visit_value_mut,
};
use uam_ir::{Assign, Inst, Ir, List, NodeId, Rvalue, SigId, VarId, VarMode};

use crate::changes::{Changes, MAX_NESTED_LOOPS, Writes};

/// Uses the source of a copy in the place of the copy, for whole variables and for each component
/// of a vector.
pub fn do_copy_propagation_elements(ir: &mut Ir) -> bool {
    let mut v = CopyPropagation {
        copies: vec![Copies::default()],
        kills: HashMap::new(),
        killed_all: false,
        changes: Changes::default(),
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.changes.count != 0
}

/// What a variable is a copy of, and which variables are copies of it.
#[doc(alias = "acp_entry")]
#[derive(Clone, Default)]
struct Entry {
    whole: Option<VarId>,
    /// A variable and the component of it, for each component.
    elements: [Option<(VarId, u8)>; 4],
    copies: HashSet<VarId>,
}

/// The copies that are known in one block. What is not in it is looked up in the one around it.
#[derive(Default)]
struct Copies {
    entries: HashMap<VarId, Entry>,
    /// Whether the block around this one still counts.
    has_outer: bool,
}

struct CopyPropagation {
    /// The innermost block is the last one. There is always one.
    copies: Vec<Copies>,
    /// The components of variables that the current block writes.
    kills: HashMap<VarId, u32>,
    killed_all: bool,
    changes: Changes,
}

impl CopyPropagation {
    fn read(&self, var: VarId) -> Option<&Entry> {
        for copies in self.copies.iter().rev() {
            if let Some(entry) = copies.entries.get(&var) {
                return Some(entry);
            }
            if !copies.has_outer {
                break;
            }
        }
        None
    }

    /// The entry of the innermost block, which starts as a copy of the one around it.
    #[doc(alias = "pull_acp")]
    fn entry(&mut self, var: VarId) -> &mut Entry {
        let known = self
            .copies
            .last()
            .is_some_and(|c| c.entries.contains_key(&var));
        let outer = if known { None } else { self.read(var).cloned() };
        let last = self.copies.len() - 1;
        let entries = &mut self.copies[last].entries;
        entries
            .entry(var)
            .or_insert_with(|| outer.unwrap_or_default())
    }

    fn erase_all(&mut self) {
        if let Some(copies) = self.copies.last_mut() {
            *copies = Copies::default();
        }
    }

    fn erase(&mut self, var: VarId, write_mask: u32) {
        self.entry(var).whole = None;
        for i in (0..4).filter(|i| write_mask & 1 << i != 0) {
            let old = self.entry(var).elements[i].take();
            self.remove_unused_copy(var, old);
        }
        for copy in std::mem::take(&mut self.entry(var).copies) {
            let entry = self.entry(copy);
            for element in &mut entry.elements {
                element.take_if(|(source, _)| *source == var);
            }
            entry.whole.take_if(|source| *source == var);
        }
    }

    /// `copy` is no copy of `source` if none of its components comes from there anymore.
    #[doc(alias = "remove_unused_var_from_dsts")]
    fn remove_unused_copy(&mut self, copy: VarId, source: Option<(VarId, u8)>) {
        let Some((source, _)) = source else {
            return;
        };
        let elements = &self.entry(copy).elements;
        if !elements.iter().flatten().any(|&(var, _)| var == source) {
            self.entry(source).copies.remove(&copy);
        }
    }

    fn write_elements(&mut self, lhs: VarId, rhs: VarId, write_mask: u32, swizzle: [u8; 4]) {
        self.entry(lhs).whole = None;
        for i in (0..4).filter(|i| write_mask & 1 << i != 0) {
            let old = self.entry(lhs).elements[i].replace((rhs, swizzle[i]));
            self.remove_unused_copy(lhs, old);
        }
        self.entry(rhs).copies.insert(lhs);
    }

    /// The write has already erased what was known about `lhs`.
    fn write_whole(&mut self, ir: &Ir, lhs: VarId, rhs: VarId) {
        let entry = self.entry(lhs);
        entry.whole = Some(rhs);
        if ir[lhs].ty.is_vector() {
            entry.elements = std::array::from_fn(|i| Some((rhs, i as u8)));
        }
        self.entry(rhs).copies.insert(lhs);
    }

    fn kill(&mut self, var: VarId, write_mask: u32) {
        self.erase(var, write_mask);
        *self.kills.entry(var).or_default() |= write_mask;
    }

    /// Visits a list with its own state and returns what the list writes.
    fn visit_block(&mut self, ir: &mut Ir, list: List, copies: Copies) -> Writes {
        let kills = std::mem::take(&mut self.kills);
        let killed_all = std::mem::replace(&mut self.killed_all, false);
        self.copies.push(copies);
        visit_list_mut(self, ir, list);
        self.copies.pop();
        (
            std::mem::replace(&mut self.kills, kills),
            std::mem::replace(&mut self.killed_all, killed_all),
        )
    }

    fn visit_loop(&mut self, ir: &mut Ir, body: List) {
        if self.changes.loops == MAX_NESTED_LOOPS {
            self.kill_all((HashMap::new(), true));
            return;
        }
        self.changes.loops += 1;
        // Copies from in front of the loop count only if the loop does not write them, which the
        // first visit finds out.
        let writes = self.changes.settled(body).unwrap_or_else(|| {
            let before = self.changes.count;
            let writes = self.visit_block(ir, body, Copies::default());
            self.changes.settle(body, before, &writes);
            writes
        });
        self.kill_all(writes);
        let copies = Copies {
            has_outer: true,
            ..Copies::default()
        };
        let writes = self.visit_block(ir, body, copies);
        self.kill_all(writes);
        self.changes.loops -= 1;
    }

    #[doc(alias = "handle_loop")]
    fn kill_all(&mut self, (kills, killed_all): Writes) {
        if killed_all {
            self.erase_all();
            self.killed_all = true;
        }
        for (var, mask) in kills {
            self.kill(var, mask);
        }
    }

    fn add_copy(&mut self, ir: &Ir, assign: &Assign) {
        if assign.condition.is_some() {
            return;
        }
        let is_shared = |var: VarId| {
            matches!(
                ir[var].data.mode,
                VarMode::ShaderStorage | VarMode::ShaderShared
            )
        };
        let differ = |a: VarId, b: VarId| ir[a].data.precise != ir[b].data.precise;
        if let (Some(lhs), Some(rhs)) = (assign.whole_variable_written(ir), assign.rhs.as_var())
            && lhs != rhs
        {
            if !is_shared(lhs) && !is_shared(rhs) && !differ(lhs, rhs) {
                self.write_whole(ir, lhs, rhs);
            }
            return;
        }
        let Rvalue::Var(lhs) = assign.lhs else {
            return;
        };
        let (rhs, from) = match &assign.rhs {
            Rvalue::Var(rhs) => (rhs.var, [0, 1, 2, 3]),
            Rvalue::Swizzle(s) => match s.value.as_var() {
                Some(rhs) => (rhs, s.mask.components),
                None => return,
            },
            _ => return,
        };
        if !(lhs.ty.is_scalar() || lhs.ty.is_vector()) || is_shared(lhs.var) || is_shared(rhs) {
            return;
        }
        let mut write_mask = assign.write_mask;
        let mut swizzle = [0; 4];
        for (from, i) in from
            .iter()
            .zip((0..4).filter(|i| assign.write_mask & 1 << i != 0))
        {
            swizzle[i] = *from;
        }
        if lhs.var == rhs {
            // A component that is written is no source for the ones behind it.
            for (i, from) in from.iter().enumerate() {
                if assign.write_mask & 1 << from != 0 {
                    write_mask &= !(1 << i);
                }
            }
        }
        if !differ(lhs.var, rhs) {
            self.write_elements(lhs.var, rhs, write_mask, swizzle);
        }
    }
}

impl VisitorMut for CopyPropagation {
    const REPLACE: Replace = Replace::Leave;

    fn enter_value(&mut self, _: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        if let Rvalue::Var(deref) = value
            && !at.in_assignee
            && let Some(source) = self.read(deref.var).and_then(|entry| entry.whole)
        {
            deref.var = source;
            self.changes.count += 1;
        }
        Flow::Continue
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        if !matches!(value, Rvalue::Swizzle(_)) {
            replace_in_value(self, ir, value, at);
        }
        Flow::Continue
    }

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if at.in_assignee {
            return;
        }
        let (var, components, count) = match value {
            Rvalue::Var(d) => (d.var, [0, 1, 2, 3], d.ty.vector_elements),
            Rvalue::Swizzle(s) => match s.value.as_var() {
                Some(var) => (var, s.mask.components, s.mask.count),
                None => return,
            },
            _ => return,
        };
        let Some(entry) = self.read(var) else {
            return;
        };
        let count = usize::from(count);
        let mut sources = [0; 4];
        let mut source = None;
        for (to, &component) in sources.iter_mut().zip(&components[..count]) {
            let Some((from, channel)) = entry.elements[usize::from(component)] else {
                return;
            };
            if *source.get_or_insert(from) != from {
                return;
            }
            *to = channel;
        }
        let Some(source) = source else {
            return;
        };
        if source == var && sources[..count] == components[..count] {
            return;
        }
        *value = Rvalue::swizzle(ir.deref(source), sources, count as u32);
        self.changes.count += 1;
    }

    fn enter_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        self.visit_block(ir, ir[sig].body, Copies::default());
        Flow::Skip
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Call(call) => {
                let parameters = ir[call.callee].parameters.clone();
                let is_written = |ir: &Ir, var: VarId| {
                    matches!(
                        ir[var].data.mode,
                        VarMode::FunctionOut | VarMode::FunctionInout
                    )
                };
                for (&parameter, arg) in parameters.iter().zip(&mut call.args) {
                    if !is_written(ir, parameter) {
                        visit_value_mut(self, ir, arg, At::read(node));
                    }
                }
                if ir[call.callee].intrinsic == uam_ir::Intrinsic::Invalid {
                    self.erase_all();
                    self.killed_all = true;
                    return Flow::Skip;
                }
                let written = parameters
                    .iter()
                    .zip(&call.args)
                    .filter(|(parameter, _)| is_written(ir, **parameter))
                    .map(|(_, arg)| arg);
                for value in call.return_deref.iter().chain(written) {
                    if let Some(var) = value.variable_referenced() {
                        self.kill(var, !0);
                    }
                }
                Flow::Skip
            }
            &mut Inst::If(ref mut condition, then, otherwise) => {
                visit_value_mut(self, ir, condition, At::read(node));
                let blocks = [then, otherwise].map(|list| {
                    let copies = Copies {
                        has_outer: true,
                        ..Copies::default()
                    };
                    self.visit_block(ir, list, copies)
                });
                if blocks.iter().any(|(_, killed_all)| *killed_all) {
                    self.erase_all();
                    self.killed_all = true;
                } else {
                    for (var, mask) in blocks.into_iter().flat_map(|(kills, _)| kills) {
                        self.kill(var, mask);
                    }
                }
                Flow::Skip
            }
            &mut Inst::Loop(body) => {
                self.visit_loop(ir, body);
                Flow::Skip
            }
            _ => Flow::Continue,
        }
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            uam_ir::visit::replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        };
        if let Some(var) = assign.lhs.variable_referenced() {
            let is_vector = assign.lhs.as_var().is_some() && ir[var].ty.is_vector();
            self.kill(var, if is_vector { assign.write_mask } else { !0 });
        }
        self.add_copy(ir, assign);
        Flow::Continue
    }
}
