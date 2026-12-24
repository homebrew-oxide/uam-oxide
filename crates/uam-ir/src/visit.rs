// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Walks over instructions and values in the order of the original.
//!
//! [`Visitor`] looks at things, [`VisitorMut`] changes them on the way. Both have a function that is
//! called in front of the parts of something and one that is called behind them.
//!
//! A [`VisitorMut`] gets the instruction that is visited out of its node, so it can change the
//! instruction and the rest of the [`Ir`] at the same time. It may add instructions to the list
//! around the node and take the node out of it. What is added in front of the node or behind it is
//! not visited.

use crate::{Inst, Ir, List, LodInfo, NodeId, Rvalue, SigId, VarId};

/// What comes behind a function of a visitor.
#[doc(alias = "ir_visitor_status")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    /// Leaves out what this thing is made of and does not call the function behind it. Only the
    /// functions that enter something can say this.
    #[doc(alias = "visit_continue_with_parent")]
    Skip,
    Stop,
}

/// Where a value stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    /// The innermost instruction around it.
    #[doc(alias = "base_ir")]
    pub node: NodeId,
    /// Whether it is written and not read.
    pub in_assignee: bool,
}

impl At {
    /// A value of `node` that is read.
    pub fn read(node: NodeId) -> Self {
        Self {
            node,
            in_assignee: false,
        }
    }

    fn write(node: NodeId) -> Self {
        Self {
            node,
            in_assignee: true,
        }
    }
}

/// Gives back [`Flow::Stop`], everything else goes on.
macro_rules! stop {
    ($flow:expr) => {
        if $flow == Flow::Stop {
            return Flow::Stop;
        }
    };
}

/// Like [`stop!`], for a function that enters something.
macro_rules! enter {
    ($flow:expr) => {
        match $flow {
            Flow::Continue => {}
            Flow::Skip => return Flow::Continue,
            Flow::Stop => return Flow::Stop,
        }
    };
}

/// Looks at instructions and values.
#[doc(alias = "ir_hierarchical_visitor")]
#[expect(unused_variables, reason = "the names are for the documentation")]
pub trait Visitor {
    /// The declaration of a variable, or a parameter.
    fn variable(&mut self, ir: &Ir, var: VarId) -> Flow {
        Flow::Continue
    }

    /// Any other instruction.
    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        Flow::Continue
    }

    /// Not called for jumps in loops and barriers, which have no parts.
    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        Flow::Continue
    }

    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        Flow::Continue
    }

    fn leave_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        Flow::Continue
    }

    /// Not called for variables and constants, which have no parts.
    fn leave_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        Flow::Continue
    }
}

#[doc(alias = "visit_list_elements")]
pub fn visit_list(v: &mut (impl Visitor + ?Sized), ir: &Ir, list: List) -> Flow {
    for node in ir.iter(list) {
        stop!(visit_node(v, ir, node));
    }
    Flow::Continue
}

pub fn visit_signature(v: &mut (impl Visitor + ?Sized), ir: &Ir, sig: SigId) -> Flow {
    enter!(v.enter_signature(ir, sig));
    for &parameter in &ir[sig].parameters {
        stop!(v.variable(ir, parameter));
    }
    stop!(visit_list(v, ir, ir[sig].body));
    v.leave_signature(ir, sig)
}

pub fn visit_node(v: &mut (impl Visitor + ?Sized), ir: &Ir, node: NodeId) -> Flow {
    let inst = &ir[node];
    if let Inst::Variable(var) = *inst {
        return v.variable(ir, var);
    }
    enter!(v.enter(ir, node));
    match inst {
        Inst::Break | Inst::Continue | Inst::Barrier => return Flow::Continue,
        Inst::Function(function) => {
            for &sig in &ir[*function].signatures {
                stop!(visit_signature(v, ir, sig));
            }
        }
        Inst::Assign(a) => {
            stop!(visit_value(v, ir, &a.lhs, At::write(node)));
            stop!(visit_value(v, ir, &a.rhs, At::read(node)));
            if let Some(condition) = &a.condition {
                stop!(visit_value(v, ir, condition, At::read(node)));
            }
        }
        Inst::Call(c) => {
            if let Some(result) = &c.return_deref {
                stop!(visit_value(v, ir, result, At::write(node)));
            }
            for arg in &c.args {
                stop!(visit_value(v, ir, arg, At::read(node)));
            }
        }
        &Inst::If(ref condition, then, otherwise) => {
            stop!(visit_value(v, ir, condition, At::read(node)));
            stop!(visit_list(v, ir, then));
            stop!(visit_list(v, ir, otherwise));
        }
        &Inst::Loop(body) => stop!(visit_list(v, ir, body)),
        _ => {
            for value in inst.values() {
                stop!(visit_value(v, ir, value, At::read(node)));
            }
        }
    }
    v.leave(ir, node)
}

pub fn visit_value(v: &mut (impl Visitor + ?Sized), ir: &Ir, value: &Rvalue, at: At) -> Flow {
    enter!(v.enter_value(ir, value, at));
    match value {
        Rvalue::Error | Rvalue::Constant(_) | Rvalue::Var(_) => return Flow::Continue,
        Rvalue::Index(i) => {
            stop!(visit_value(v, ir, &i.index, At::read(at.node)));
            stop!(visit_value(v, ir, &i.array, at));
        }
        Rvalue::Field(f) => stop!(visit_value(v, ir, &f.record, at)),
        Rvalue::Swizzle(s) => stop!(visit_value(v, ir, &s.value, at)),
        Rvalue::Expr(e) => {
            for operand in &e.operands {
                stop!(visit_value(v, ir, operand, at));
            }
        }
        Rvalue::Texture(_) => {
            for operand in value.operands() {
                stop!(visit_value(v, ir, operand, at));
            }
        }
    }
    v.leave_value(ir, value, at)
}

/// When [`VisitorMut::replace`] is called for the values that something is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replace {
    Never,
    /// In front of the visits to the values.
    #[doc(alias = "ir_rvalue_enter_visitor")]
    Enter,
    /// Behind the visits to all of the values.
    #[doc(alias = "ir_rvalue_visitor")]
    Leave,
}

/// Changes instructions and values.
///
/// A visitor that replaces values sets [`VisitorMut::REPLACE`] and does its work in
/// [`VisitorMut::replace`]. If it has its own function to enter or leave something, that function
/// calls [`replace_in_inst`] or [`replace_in_value`] for the things that it does not handle.
#[doc(alias = "ir_hierarchical_visitor")]
#[expect(unused_variables, reason = "the names are for the documentation")]
pub trait VisitorMut {
    const REPLACE: Replace = Replace::Never;

    /// Called for each value that is read as a part of something, to put another one in its place.
    /// Not called for samplers and for what is written.
    #[doc(alias = "handle_rvalue")]
    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {}

    /// The declaration of a variable, or a parameter.
    fn variable(&mut self, ir: &mut Ir, var: VarId) -> Flow {
        Flow::Continue
    }

    /// Any other instruction. `inst` is what stands in `node`.
    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if Self::REPLACE == Replace::Enter {
            replace_in_inst(self, ir, node, inst);
        }
        Flow::Continue
    }

    /// Not called for jumps in loops and barriers, which have no parts.
    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if Self::REPLACE == Replace::Leave {
            replace_in_inst(self, ir, node, inst);
        }
        Flow::Continue
    }

    fn enter_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        Flow::Continue
    }

    fn leave_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        if Self::REPLACE == Replace::Enter {
            replace_in_value(self, ir, value, at);
        }
        Flow::Continue
    }

    /// Not called for variables and constants, which have no parts.
    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        if Self::REPLACE == Replace::Leave {
            replace_in_value(self, ir, value, at);
        }
        Flow::Continue
    }
}

/// Calls [`VisitorMut::replace`] for the values that stand directly in an instruction and are read.
#[doc(alias = "rvalue_visit")]
pub fn replace_in_inst(
    v: &mut (impl VisitorMut + ?Sized),
    ir: &mut Ir,
    node: NodeId,
    inst: &mut Inst,
) {
    let at = At::read(node);
    match inst {
        Inst::Assign(a) => {
            v.replace(ir, &mut a.rhs, at);
            if let Some(condition) = &mut a.condition {
                v.replace(ir, condition, at);
            }
        }
        Inst::Call(c) => {
            for arg in &mut c.args {
                v.replace(ir, arg, at);
            }
        }
        Inst::If(value, ..)
        | Inst::EmitVertex(value)
        | Inst::EndPrimitive(value)
        | Inst::Return(Some(value))
        | Inst::Discard(Some(value)) => v.replace(ir, value, at),
        _ => {}
    }
}

/// Calls [`VisitorMut::replace`] for the values that a value is made of.
#[doc(alias = "rvalue_visit")]
pub fn replace_in_value(
    v: &mut (impl VisitorMut + ?Sized),
    ir: &mut Ir,
    value: &mut Rvalue,
    at: At,
) {
    match value {
        Rvalue::Error | Rvalue::Constant(_) | Rvalue::Var(_) => {}
        Rvalue::Index(i) => {
            v.replace(ir, &mut i.index, At::read(at.node));
            v.replace(ir, &mut i.array, at);
        }
        Rvalue::Field(f) => v.replace(ir, &mut f.record, at),
        Rvalue::Swizzle(s) => v.replace(ir, &mut s.value, at),
        Rvalue::Expr(e) => {
            for operand in &mut e.operands {
                v.replace(ir, operand, at);
            }
        }
        Rvalue::Texture(t) => {
            for part in [
                &mut t.coordinate,
                &mut t.projector,
                &mut t.shadow_comparator,
                &mut t.offset,
            ]
            .into_iter()
            .flatten()
            {
                v.replace(ir, part, at);
            }
            match &mut t.lod_info {
                LodInfo::None => {}
                LodInfo::Lod(lod) => v.replace(ir, lod, at),
                LodInfo::Grad(x, y) => {
                    v.replace(ir, x, at);
                    v.replace(ir, y, at);
                }
            }
        }
    }
}

#[doc(alias = "visit_list_elements")]
pub fn visit_list_mut(v: &mut (impl VisitorMut + ?Sized), ir: &mut Ir, list: List) -> Flow {
    let mut next = ir.first(list);
    while let Some(node) = next {
        next = ir.next(node);
        stop!(visit_node_mut(v, ir, node));
    }
    Flow::Continue
}

pub fn visit_signature_mut(v: &mut (impl VisitorMut + ?Sized), ir: &mut Ir, sig: SigId) -> Flow {
    enter!(v.enter_signature(ir, sig));
    for i in 0..ir[sig].parameters.len() {
        stop!(v.variable(ir, ir[sig].parameters[i]));
    }
    stop!(visit_list_mut(v, ir, ir[sig].body));
    v.leave_signature(ir, sig)
}

pub fn visit_node_mut(v: &mut (impl VisitorMut + ?Sized), ir: &mut Ir, node: NodeId) -> Flow {
    if let Inst::Variable(var) = ir[node] {
        return v.variable(ir, var);
    }
    let mut inst = ir.take(node);
    let entered = v.enter(ir, node, &mut inst);
    let flow = if entered == Flow::Continue {
        visit_inst_mut(v, ir, node, &mut inst)
    } else {
        entered
    };
    ir.put(node, inst);
    if flow == Flow::Stop {
        Flow::Stop
    } else {
        Flow::Continue
    }
}

/// Visits the parts of an instruction that was entered and leaves it. The instruction is back in
/// its node while the lists in it are visited.
fn visit_inst_mut(
    v: &mut (impl VisitorMut + ?Sized),
    ir: &mut Ir,
    node: NodeId,
    inst: &mut Inst,
) -> Flow {
    let lists = match inst {
        Inst::Break | Inst::Continue | Inst::Barrier => return Flow::Continue,
        &mut Inst::Function(function) => {
            let mut flow = Flow::Continue;
            ir.put(node, Inst::Function(function));
            for sig in ir[function].signatures.clone() {
                flow = visit_signature_mut(v, ir, sig);
                if flow == Flow::Stop {
                    break;
                }
            }
            ir.take(node);
            stop!(flow);
            return v.leave(ir, node, inst);
        }
        Inst::Assign(a) => {
            stop!(visit_value_mut(v, ir, &mut a.lhs, At::write(node)));
            stop!(visit_value_mut(v, ir, &mut a.rhs, At::read(node)));
            if let Some(condition) = &mut a.condition {
                stop!(visit_value_mut(v, ir, condition, At::read(node)));
            }
            return v.leave(ir, node, inst);
        }
        Inst::Call(c) => {
            if let Some(result) = &mut c.return_deref {
                stop!(visit_value_mut(v, ir, result, At::write(node)));
            }
            for arg in &mut c.args {
                stop!(visit_value_mut(v, ir, arg, At::read(node)));
            }
            return v.leave(ir, node, inst);
        }
        Inst::If(condition, then, otherwise) => {
            stop!(visit_value_mut(v, ir, condition, At::read(node)));
            [Some(*then), Some(*otherwise)]
        }
        &mut Inst::Loop(body) => [Some(body), None],
        _ => {
            for value in inst.values_mut() {
                stop!(visit_value_mut(v, ir, value, At::read(node)));
            }
            return v.leave(ir, node, inst);
        }
    };
    ir.put(node, std::mem::replace(inst, Inst::Barrier));
    let mut flow = Flow::Continue;
    for list in lists.into_iter().flatten() {
        flow = visit_list_mut(v, ir, list);
        if flow == Flow::Stop {
            break;
        }
    }
    *inst = ir.take(node);
    stop!(flow);
    v.leave(ir, node, inst)
}

pub fn visit_value_mut(
    v: &mut (impl VisitorMut + ?Sized),
    ir: &mut Ir,
    value: &mut Rvalue,
    at: At,
) -> Flow {
    enter!(v.enter_value(ir, value, at));
    match value {
        Rvalue::Error | Rvalue::Constant(_) | Rvalue::Var(_) => return Flow::Continue,
        Rvalue::Index(i) => {
            stop!(visit_value_mut(v, ir, &mut i.index, At::read(at.node)));
            stop!(visit_value_mut(v, ir, &mut i.array, at));
        }
        Rvalue::Field(f) => stop!(visit_value_mut(v, ir, &mut f.record, at)),
        Rvalue::Swizzle(s) => stop!(visit_value_mut(v, ir, &mut s.value, at)),
        Rvalue::Expr(e) => {
            for operand in &mut e.operands {
                stop!(visit_value_mut(v, ir, operand, at));
            }
        }
        Rvalue::Texture(_) => {
            for operand in value.operands_mut() {
                stop!(visit_value_mut(v, ir, operand, at));
            }
        }
    }
    v.leave_value(ir, value, at)
}

impl Rvalue {
    /// Calls a function for this value and all values that it is made of, the outer ones first.
    /// Stops when the function returns `true` and returns whether it did.
    #[doc(alias = "visit_tree")]
    pub fn any(&self, test: &mut impl FnMut(&Self) -> bool) -> bool {
        if test(self) {
            return true;
        }
        match self {
            Self::Error | Self::Constant(_) | Self::Var(_) => false,
            Self::Index(i) => i.index.any(test) || i.array.any(test),
            Self::Field(f) => f.record.any(test),
            Self::Swizzle(s) => s.value.any(test),
            Self::Expr(e) => e.operands.iter().any(|o| o.any(test)),
            Self::Texture(_) => self.operands().into_iter().any(|o| o.any(test)),
        }
    }

    /// Whether a variable is read or written somewhere in the value.
    #[doc(alias = "dereferences_variable")]
    pub fn uses(&self, var: VarId) -> bool {
        self.any(&mut |value| value.as_var() == Some(var))
    }
}

/// Calls a function with the first and the last node of each basic block. A block ends with a call
/// or with something that changes which instruction is next.
///
/// The blocks inside of an instruction come behind the one that it ends. Functions do not end a
/// block, so the global instructions come behind the blocks of all functions.
#[doc(alias = "call_for_basic_blocks")]
pub fn for_basic_blocks(ir: &mut Ir, list: List, call: &mut impl FnMut(&mut Ir, NodeId, NodeId)) {
    let mut leader = None;
    let mut last = None;
    let mut next = ir.first(list);
    while let Some(node) = next {
        let first = *leader.get_or_insert(node);
        let lists = match ir[node] {
            Inst::If(_, then, otherwise) => [Some(then), Some(otherwise)],
            Inst::Loop(body) => [Some(body), None],
            Inst::Function(function) => {
                for sig in ir[function].signatures.clone() {
                    for_basic_blocks(ir, ir[sig].body, call);
                }
                last = Some(node);
                next = ir.next(node);
                continue;
            }
            Inst::Call(_) => [None, None],
            ref inst if inst.is_jump() => [None, None],
            _ => {
                last = Some(node);
                next = ir.next(node);
                continue;
            }
        };
        call(ir, first, node);
        leader = None;
        for list in lists.into_iter().flatten() {
            for_basic_blocks(ir, list, call);
        }
        next = ir.next(node);
    }
    if let (Some(first), Some(last)) = (leader, last) {
        call(ir, first, last);
    }
}

#[cfg(test)]
mod tests {
    use uam_types::Type;

    use super::*;
    use crate::{Assign, Op, VarMode, Variable, build};

    /// `x = a[i] + a[x];` in an `if (c)` in a function.
    fn example() -> (Ir, Vec<VarId>, NodeId) {
        let mut ir = Ir::default();
        let types = [
            ("x", Type::INT),
            ("a", Type::array(Type::INT, 3)),
            ("i", Type::INT),
            ("c", Type::BOOL),
        ];
        let vars: Vec<_> = types
            .iter()
            .map(|&(name, ty)| ir.add_var(Variable::new(ty, name, VarMode::Auto)))
            .collect();
        let [x, a, i, c] = [0, 1, 2, 3].map(|v| Rvalue::from(ir.deref(vars[v])));
        let sum = build::add(Rvalue::index(a.clone(), i), Rvalue::index(a, x.clone()));
        let then = ir.new_list();
        let assign = ir.emit(then, Inst::Assign(Assign::new(x, sum, None)));
        let otherwise = ir.new_list();
        ir.emit(ir.body, Inst::If(c, then, otherwise));
        (ir, vars, assign)
    }

    #[test]
    fn order_of_values() {
        struct Names(Vec<(&'static str, bool)>);
        impl Visitor for Names {
            fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
                if let Some(var) = value.as_var() {
                    self.0.push((ir[var].name(), at.in_assignee));
                }
                Flow::Continue
            }
        }
        let (ir, ..) = example();
        let mut names = Names(Vec::new());
        visit_list(&mut names, &ir, ir.body);
        let read = ["c", "i", "a", "x", "a"].map(|name| (name, false));
        assert_eq!(names.0[0], read[0]);
        assert_eq!(names.0[1], ("x", true));
        assert_eq!(names.0[2..], read[1..]);
    }

    #[test]
    fn replaces_sums_behind_their_operands() {
        struct Sums(Vec<&'static str>);
        impl VisitorMut for Sums {
            const REPLACE: Replace = Replace::Leave;

            fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
                match value {
                    Rvalue::Expr(e) if e.op == Op::Add => {
                        let temp = ir.new_var(e.ty, "", VarMode::Temporary);
                        let declaration = ir.new_node(Inst::Variable(temp));
                        ir.insert_before(at.node, declaration);
                        *value = ir.deref(temp).into();
                        self.0.push("sum");
                    }
                    Rvalue::Index(_) => self.0.push("index"),
                    _ => self.0.push("other"),
                }
            }
        }
        let (mut ir, _, assign) = example();
        let mut sums = Sums(Vec::new());
        let body = ir.body;
        visit_list_mut(&mut sums, &mut ir, body);
        let parts = ["other"; 4].into_iter();
        let expected: Vec<_> = parts.chain(["index", "index", "sum", "other"]).collect();
        assert_eq!(sums.0, expected);
        assert!(matches!(
            ir.prev(assign).map(|node| &ir[node]),
            Some(Inst::Variable(_))
        ));
    }

    #[test]
    fn counts_uses() {
        let (ir, vars, assign) = example();
        let uses = crate::Uses::of_list(&ir, ir.body);
        let x = &uses.vars[&vars[0]];
        assert_eq!((x.referenced, x.assigned, x.declared), (2, 1, false));
        assert!(x.assignments.is_empty());
        assert_eq!(uses.vars[&vars[1]].referenced, 2);
        assert!(matches!(&ir[assign], Inst::Assign(a) if a.rhs.uses(vars[2])));
    }

    #[test]
    fn basic_blocks() {
        let (mut ir, _, assign) = example();
        let body = ir.body;
        let first = ir.first(body);
        let barrier = ir.emit(body, Inst::Barrier);
        let end = ir.emit(body, Inst::Barrier);
        let mut blocks = Vec::new();
        for_basic_blocks(&mut ir, body, &mut |_, first, last| {
            blocks.push((Some(first), last));
        });
        let branch = first.unwrap_or(barrier);
        assert_eq!(
            blocks,
            [
                (first, branch),
                (Some(assign), assign),
                (Some(barrier), end)
            ]
        );
    }
}
