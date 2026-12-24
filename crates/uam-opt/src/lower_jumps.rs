// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Luca Barbieri

use uam_ir::{Assign, Inst, Ir, List, NodeId, Rvalue, SigId, VarId, VarMode};
use uam_types::Type;

/// Moves jumps out of an `if` and gives functions except `main` one `return` at the end, so that
/// they can be inlined. A flag tells the instructions behind an earlier `return` not to run.
///
/// The original can also remove `continue` and `break`, which is not switched on.
pub fn do_lower_jumps(ir: &mut Ir) -> bool {
    lower_jumps(ir, false)
}

/// Gives `main` one end, so that instructions can be added there.
pub fn lower_main_returns(ir: &mut Ir) {
    lower_jumps(ir, true);
}

fn lower_jumps(ir: &mut Ir, only_main: bool) -> bool {
    let mut progress = false;
    loop {
        let mut v = LowerJumps {
            only_main,
            ..LowerJumps::default()
        };
        for node in ir.nodes(ir.body) {
            v.visit(ir, node);
        }
        if !v.progress {
            return progress;
        }
        progress = true;
    }
}

/// How far a jump at the end of a block goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Strength {
    #[default]
    None,
    AlwaysClearsExecuteFlag,
    Continue,
    Break,
    Return,
}

impl Strength {
    #[doc(alias = "get_jump_strength")]
    fn of(ir: &Ir, node: Option<NodeId>) -> Self {
        match node.map(|node| &ir[node]) {
            Some(Inst::Continue) => Self::Continue,
            Some(Inst::Break) => Self::Break,
            Some(Inst::Return(_)) => Self::Return,
            _ => Self::None,
        }
    }
}

#[doc(alias = "block_record")]
#[derive(Clone, Copy, Default)]
struct Block {
    min_strength: Strength,
    may_clear_execute_flag: bool,
}

/// The innermost loop, or the function if there is none.
#[doc(alias = "loop_record")]
#[derive(Clone, Copy, Default)]
struct Loop {
    /// The instructions of the loop or of the function.
    body: Option<List>,
    is_loop: bool,
    may_set_return_flag: bool,
    execute_flag: Option<VarId>,
}

#[doc(alias = "function_record")]
#[derive(Clone, Copy, Default)]
struct Function {
    sig: Option<SigId>,
    return_flag: Option<VarId>,
    return_value: Option<VarId>,
    lower_return: bool,
}

#[derive(Default)]
struct LowerJumps {
    /// Leaves all jumps in place except each `return` of `main`.
    only_main: bool,
    progress: bool,
    function: Function,
    innermost: Loop,
    block: Block,
}

/// Declares a flag at the start of a list and gives it a value.
fn declare_flag(ir: &mut Ir, list: List, value: bool) -> VarId {
    let flag = ir.new_var(Type::BOOL, "", VarMode::Temporary);
    let assign = ir.new_node(set_flag(ir, flag, value));
    ir.push_head(list, assign);
    let declaration = ir.new_node(Inst::Variable(flag));
    ir.push_head(list, declaration);
    flag
}

fn set_flag(ir: &Ir, flag: VarId, value: bool) -> Inst {
    Inst::Assign(Assign::new(ir.deref(flag), value, None))
}

/// Moves everything behind a node to the end of a list.
#[doc(alias = "move_outer_block_inside")]
fn move_rest(ir: &mut Ir, node: NodeId, list: List) {
    if let Some(next) = ir.next(node) {
        ir.move_tail(next, list);
    }
}

impl LowerJumps {
    #[doc(alias = "truncate_after_instruction")]
    fn truncate_after(&mut self, ir: &mut Ir, node: NodeId) {
        while let Some(next) = ir.next(node) {
            ir.remove(next);
            self.progress = true;
        }
    }

    fn body(&self, ir: &Ir) -> List {
        self.function.sig.map_or(ir.body, |sig| ir[sig].body)
    }

    fn returns_nothing(&self, ir: &Ir) -> bool {
        self.function
            .sig
            .is_none_or(|sig| ir[sig].return_type.is_void())
    }

    fn return_flag(&mut self, ir: &mut Ir) -> VarId {
        let body = self.body(ir);
        *self
            .function
            .return_flag
            .get_or_insert_with(|| declare_flag(ir, body, false))
    }

    fn execute_flag(&mut self, ir: &mut Ir) -> VarId {
        let body = self.innermost.body.unwrap_or(ir.body);
        *self
            .innermost
            .execute_flag
            .get_or_insert_with(|| declare_flag(ir, body, true))
    }

    /// Writes the flag and the value in front of a `return`.
    fn insert_lowered_return(&mut self, ir: &mut Ir, node: NodeId) {
        let flag = self.return_flag(ir);
        let value = match &mut ir[node] {
            Inst::Return(value) => value.take(),
            _ => None,
        };
        if let Some(value) = value
            && let Some(sig) = self.function.sig
        {
            let result = self.function.return_value.unwrap_or_else(|| {
                let result = ir.new_var(ir[sig].return_type, "", VarMode::Temporary);
                let declaration = ir.new_node(Inst::Variable(result));
                ir.push_head(ir[sig].body, declaration);
                result
            });
            self.function.return_value = Some(result);
            let assign = Inst::Assign(Assign::new(ir.deref(result), value, None));
            let assign = ir.new_node(assign);
            ir.insert_before(node, assign);
        }
        let assign = ir.new_node(set_flag(ir, flag, true));
        ir.insert_before(node, assign);
        self.innermost.may_set_return_flag = true;
    }

    fn visit_block(&mut self, ir: &mut Ir, list: List) -> Block {
        self.visit_from(ir, ir.first(list))
    }

    /// Visits a node and everything behind it, also what is added on the way.
    fn visit_from(&mut self, ir: &mut Ir, first: Option<NodeId>) -> Block {
        let saved = std::mem::take(&mut self.block);
        let mut next = first;
        while let Some(node) = next {
            self.visit(ir, node);
            next = ir.next(node);
        }
        std::mem::replace(&mut self.block, saved)
    }

    fn visit(&mut self, ir: &mut Ir, node: NodeId) {
        match ir[node] {
            Inst::Break | Inst::Continue | Inst::Return(_) => {
                self.truncate_after(ir, node);
                self.block.min_strength = Strength::of(ir, Some(node));
            }
            Inst::If(_, then, otherwise) => self.visit_if(ir, node, [then, otherwise]),
            Inst::Loop(body) => self.visit_loop(ir, node, body),
            Inst::Function(function) => {
                for sig in ir[function].signatures.clone() {
                    self.visit_signature(ir, sig);
                }
            }
            _ => {}
        }
    }

    /// Removes jumps from the ends of both branches where that is possible, or makes weaker ones
    /// of them.
    fn lower_branches(
        &mut self,
        ir: &mut Ir,
        node: NodeId,
        jumps: &mut [Option<NodeId>; 2],
        blocks: &mut [Block; 2],
    ) {
        loop {
            let strengths = [0, 1].map(|i| match jumps[i] {
                Some(_) => blocks[i].min_strength,
                None => Strength::None,
            });
            if !self.only_main
                && strengths[0] == strengths[1]
                && let [Some(a), Some(b)] = *jumps
            {
                let jump = match strengths[0] {
                    Strength::Continue => Some(Inst::Continue),
                    Strength::Break => Some(Inst::Break),
                    Strength::Return if self.returns_nothing(ir) => Some(Inst::Return(None)),
                    _ => None,
                };
                if let Some(jump) = jump {
                    let jump = ir.new_node(jump);
                    ir.insert_after(node, jump);
                    ir.remove(a);
                    ir.remove(b);
                    self.progress = true;
                    *jumps = [None, None];
                    blocks[0].min_strength = Strength::None;
                    blocks[1].min_strength = Strength::None;
                    return;
                }
            }
            // Only `return` is lowered, so there is no need to look at the weaker one first.
            let is_return = |i: &usize| strengths[*i] == Strength::Return;
            let Some(i) = (0..2)
                .find(is_return)
                .filter(|_| self.function.lower_return)
            else {
                return;
            };
            let Some(jump) = jumps[i] else {
                return;
            };
            self.insert_lowered_return(ir, jump);
            if self.innermost.is_loop {
                ir[jump] = Inst::Break;
                blocks[i].min_strength = Strength::Break;
            } else {
                let flag = self.execute_flag(ir);
                ir[jump] = set_flag(ir, flag, false);
                jumps[i] = None;
                blocks[i].min_strength = Strength::AlwaysClearsExecuteFlag;
                blocks[i].may_clear_execute_flag = true;
            }
            self.progress = true;
        }
    }

    fn visit_if(&mut self, ir: &mut Ir, node: NodeId, lists: [List; 2]) {
        let mut blocks = lists.map(|list| self.visit_block(ir, list));
        loop {
            let mut jumps = lists.map(|list| {
                let last = ir.last(list);
                last.filter(|_| Strength::of(ir, last) != Strength::None)
            });
            self.lower_branches(ir, node, &mut jumps, &mut blocks);

            // A jump can stand behind the `if` when the other branch does not get there.
            let move_out = (0..2)
                .filter(|_| !self.only_main)
                .find(|&i| jumps[i].is_some() && blocks[1 - i].min_strength >= Strength::Continue);
            if let Some(i) = move_out
                && let Some(jump) = jumps[i]
            {
                ir.remove(jump);
                ir.insert_after(node, jump);
                blocks[i].min_strength = Strength::None;
                self.progress = true;
            }

            let [then, otherwise] = blocks;
            self.block.min_strength = then.min_strength.min(otherwise.min_strength);
            self.block.may_clear_execute_flag |=
                then.may_clear_execute_flag || otherwise.may_clear_execute_flag;
            if self.block.min_strength != Strength::None {
                self.truncate_after(ir, node);
                return;
            }
            if !self.block.may_clear_execute_flag {
                return;
            }
            // What follows can go into the branch that does not jump, or it needs the flag.
            let move_into = [1, 0].into_iter().find(|&i: &usize| {
                blocks[1 - i].min_strength != Strength::None && !blocks[i].may_clear_execute_flag
            });
            let Some(i) = move_into else {
                self.guard_rest(ir, node);
                return;
            };
            let Some(next) = ir.next(node) else {
                return;
            };
            ir.move_tail(next, lists[i]);
            blocks[i] = self.visit_from(ir, Some(next));
            self.progress = true;
        }
    }

    /// Puts what follows an `if` into another one that looks at the execute flag.
    fn guard_rest(&mut self, ir: &mut Ir, node: NodeId) {
        let Some(flag) = self.innermost.execute_flag else {
            return;
        };
        let mut next = ir.next(node);
        while let Some(after) = next {
            next = ir.next(after);
            match ir[after] {
                // One of these from an earlier round is not needed anymore.
                Inst::If(Rvalue::Var(condition), then, otherwise)
                    if condition.var == flag && ir.is_empty(otherwise) =>
                {
                    ir.insert_list_before(after, then);
                    ir.remove(after);
                }
                _ => self.progress = true,
            }
        }
        if ir.next(node).is_some() {
            let (then, otherwise) = (ir.new_list(), ir.new_list());
            move_rest(ir, node, then);
            let guard = ir.new_node(Inst::If(ir.deref(flag).into(), then, otherwise));
            ir.insert_after(node, guard);
        }
    }

    fn visit_loop(&mut self, ir: &mut Ir, node: NodeId, body: List) {
        let innermost = Loop {
            body: Some(body),
            is_loop: true,
            ..Loop::default()
        };
        let mut outer = std::mem::replace(&mut self.innermost, innermost);
        self.visit_block(ir, body);
        if let Some(last) = ir.last(body) {
            match Strength::of(ir, Some(last)) {
                Strength::Continue => ir.remove(last),
                Strength::Return if self.function.lower_return => {
                    self.insert_lowered_return(ir, last);
                    ir[last] = Inst::Break;
                }
                _ => {}
            }
        }
        if self.innermost.may_set_return_flag
            && let Some(flag) = self.function.return_flag
        {
            outer.may_set_return_flag = true;
            let (then, otherwise) = (ir.new_list(), ir.new_list());
            if outer.is_loop {
                ir.emit(then, Inst::Break);
            } else {
                move_rest(ir, node, otherwise);
                let value = self.function.return_value.map(|var| ir.deref(var).into());
                ir.emit(then, Inst::Return(value));
            }
            let return_if = ir.new_node(Inst::If(ir.deref(flag).into(), then, otherwise));
            ir.insert_after(node, return_if);
        }
        self.innermost = outer;
    }

    fn visit_signature(&mut self, ir: &mut Ir, sig: SigId) {
        let body = ir[sig].body;
        self.function = Function {
            sig: Some(sig),
            lower_return: (ir.function_name(sig) == "main") == self.only_main,
            ..Function::default()
        };
        self.innermost = Loop {
            body: Some(body),
            ..Loop::default()
        };
        self.visit_block(ir, body);
        if ir[sig].return_type.is_void()
            && let Some(last) = ir.last(body)
            && Strength::of(ir, Some(last)) != Strength::None
        {
            ir.remove(last);
        }
        if let Some(value) = self.function.return_value {
            let value = ir.deref(value).into();
            ir.emit(body, Inst::Return(Some(value)));
        }
        self.function = Function::default();
        self.innermost = Loop::default();
    }
}
