// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Statements that decide what runs.

use uam_ast::{Case, CaseLabel, Compound, Expr, JumpMode, Loc, Loop, LoopMode, Node, Switch};
use uam_ir::build::{Emitter, equal, logic_not, logic_or};
use uam_ir::{Constant, Deref, Inst, List, Rvalue};
use uam_types::{BaseType, Stage, Type, hash_order};

use crate::Hir;
use crate::expr::set_is_lhs;

/// The innermost `switch` around a statement.
#[doc(alias = "glsl_switch_state")]
pub(crate) struct SwitchState {
    test: Deref,
    /// Whether the case that is reached runs.
    is_fallthru: Deref,
    /// Whether the loop around the `switch` goes on behind it.
    continue_inside: Deref,
    run_default: Deref,
    labels: Vec<Label>,
    default: Option<Loc>,
}

#[doc(alias = "case_label")]
struct Label {
    value: u32,
    is_after_default: bool,
    loc: Loc,
}

fn scalar_boolean(ty: Type) -> bool {
    ty.is_boolean() && ty.is_scalar()
}

impl<'a> Hir<'a> {
    /// Adds the instructions of a statement or declaration to a list. Gives the value if it is one
    /// that can be the condition of a loop.
    pub(crate) fn node(&mut self, to: List, node: &'a Node) -> Option<Rvalue> {
        match node {
            Node::Expr(e) => return Some(self.expr(to, e)),
            Node::ExprStatement(_, e) => {
                if let Some(e) = e {
                    self.expr_statement(to, e);
                }
            }
            Node::Compound(compound) => self.compound(to, compound),
            Node::Declarators(list) => return self.declarators(to, list),
            Node::TypeSpecifier(specifier) => self.type_specifier(specifier, None),
            Node::Function(function) => {
                self.function(function, false);
            }
            Node::Definition(loc, function, body) => self.definition(*loc, function, body),
            Node::Interface(block) => self.interface_block(to, block),
            Node::If(_, condition, then, otherwise) => {
                self.selection(to, condition, then.as_deref(), otherwise.as_deref());
            }
            Node::Switch(switch) => self.switch(to, switch),
            Node::Loop(l) => self.iteration(to, l),
            Node::Jump(loc, mode, value) => self.jump(to, *loc, *mode, value.as_ref()),
            Node::TcsOutputLayout(loc) => self.tess_ctrl_output_layout(to, *loc),
            Node::GsInputLayout(loc, primitive) => self.geometry_input_layout(to, *loc, *primitive),
            Node::CsInputLayout(loc, size) => self.compute_input_layout(to, *loc, size),
            Node::Warnings(_, enable) => self.state.warnings_enabled = *enable,
        }
        None
    }

    #[doc(alias = "ast_compound_statement")]
    pub(crate) fn compound(&mut self, to: List, compound: &'a Compound) {
        if compound.new_scope {
            self.symbols.push_scope();
        }
        for node in &compound.statements {
            self.node(to, node);
        }
        if compound.new_scope {
            self.symbols.pop_scope();
        }
    }

    #[doc(alias = "ast_selection_statement")]
    fn selection(
        &mut self,
        to: List,
        condition: &Expr,
        then: Option<&'a Node>,
        otherwise: Option<&'a Node>,
    ) {
        let value = self.expr(to, condition);
        if !scalar_boolean(value.ty()) {
            self.error(
                condition.loc,
                "if-statement condition must be scalar boolean",
            );
        }
        let lists = [then, otherwise].map(|branch| {
            let list = self.ir.new_list();
            if let Some(branch) = branch {
                self.symbols.push_scope();
                self.node(list, branch);
                self.symbols.pop_scope();
            }
            list
        });
        self.ir.emit(to, Inst::If(value, lists[0], lists[1]));
    }

    #[doc(alias = "ast_jump_statement")]
    fn jump(&mut self, to: List, loc: Loc, mode: JumpMode, value: Option<&Expr>) {
        match mode {
            JumpMode::Return => self.return_statement(to, loc, value),
            JumpMode::Discard => {
                if self.state.stage != Stage::Fragment {
                    self.error(loc, "`discard' may only appear in a fragment shader");
                }
                self.ir.emit(to, Inst::Discard(None));
            }
            JumpMode::Continue => {
                let Some(l) = self.innermost_loop else {
                    self.error(loc, "continue may only appear in a loop");
                    return;
                };
                if !self.is_switch_innermost {
                    self.finish_iteration(to, l);
                    self.ir.emit(to, Inst::Continue);
                    return;
                }
                if let Some(switch) = &self.switch {
                    let is_inside = switch.continue_inside;
                    Emitter::end(&mut self.ir, to).set(is_inside, true);
                }
                self.ir.emit(to, Inst::Break);
            }
            JumpMode::Break => {
                if self.innermost_loop.is_none() && self.switch.is_none() {
                    self.error(loc, "break may only appear in a loop or a switch");
                    return;
                }
                self.ir.emit(to, Inst::Break);
            }
        }
    }

    fn return_statement(&mut self, to: List, loc: Loc, value: Option<&Expr>) {
        let Some(sig) = self.current_function else {
            return;
        };
        let ty = self.ir[sig].return_type;
        let name = self.ir.function_name(sig);
        self.found_return = true;
        let Some(value) = value else {
            if !ty.is_void() {
                self.error(
                    loc,
                    format_args!("`return' with no value, in function {name} returning non-void"),
                );
            }
            self.ir.emit(to, Inst::Return(None));
            return;
        };
        let mut value = self.expr(to, value);
        if value.ty() == ty {
            if ty.is_void() {
                self.error(
                    loc,
                    "void functions can only use `return' without a return argument",
                );
            }
        } else if !self.state.has_420pack() {
            self.error(
                loc,
                format_args!(
                    "`return' with wrong type {}, in function `{name}' returning {}",
                    value.ty().name,
                    ty.name
                ),
            );
        } else if !self.convert_implicitly(ty, &mut value) {
            self.error(
                loc,
                format_args!(
                    "could not implicitly convert return value to {}, in function `{name}'",
                    ty.name
                ),
            );
        }
        self.ir.emit(to, Inst::Return(Some(value)));
    }

    /// Leaves the loop if its condition is not true.
    #[doc(alias = "condition_to_hir")]
    fn condition(&mut self, to: List, l: &'a Loop) {
        let Some(condition) = &l.condition else {
            return;
        };
        let value = self.node(to, condition);
        let Some(value) = value.filter(|value| scalar_boolean(value.ty())) else {
            let loc = match &**condition {
                Node::Expr(e) => e.loc,
                Node::Declarators(list) => list.loc,
                _ => l.loc,
            };
            self.error(loc, "loop condition must be scalar boolean");
            return;
        };
        let then = self.ir.new_list();
        self.ir.emit(then, Inst::Break);
        let otherwise = self.ir.new_list();
        self.ir
            .emit(to, Inst::If(logic_not(value), then, otherwise));
    }

    /// What runs behind the body, also in front of each `continue`.
    fn finish_iteration(&mut self, to: List, l: &'a Loop) {
        if let Some(rest) = &l.rest {
            self.expr(to, rest);
        }
        if l.mode == LoopMode::DoWhile {
            self.condition(to, l);
        }
    }

    #[doc(alias = "ast_iteration_statement")]
    fn iteration(&mut self, to: List, l: &'a Loop) {
        if l.mode != LoopMode::DoWhile {
            self.symbols.push_scope();
        }
        if let Some(init) = &l.init {
            self.node(to, init);
        }
        let body = self.ir.new_list();
        self.ir.emit(to, Inst::Loop(body));
        let outer = self.innermost_loop.replace(l);
        let was_switch_innermost = std::mem::replace(&mut self.is_switch_innermost, false);
        if l.mode != LoopMode::DoWhile {
            self.condition(body, l);
        }
        if let Some(statement) = &l.body {
            self.node(body, statement);
        }
        self.finish_iteration(body, l);
        if l.mode != LoopMode::DoWhile {
            self.symbols.pop_scope();
        }
        self.innermost_loop = outer;
        self.is_switch_innermost = was_switch_innermost;
    }

    /// A `switch` is a loop that runs once, so `break` works in it.
    #[doc(alias = "ast_switch_statement")]
    fn switch(&mut self, to: List, switch: &'a Switch) {
        let ty = self.expr(to, &switch.test).ty();
        if !ty.is_scalar() || !ty.is_integer() {
            self.error(
                switch.test.loc,
                "switch-statement expression must be scalar integer",
            );
            return;
        }
        let mut emitter = Emitter::end(&mut self.ir, to);
        let is_fallthru = emitter.temp(Type::BOOL);
        emitter.set(is_fallthru, false);
        let continue_inside = emitter.temp(Type::BOOL);
        emitter.set(continue_inside, false);
        let run_default = emitter.temp(Type::BOOL);
        let body = self.ir.new_list();
        self.ir.emit(to, Inst::Loop(body));

        set_is_lhs(&switch.test);
        let value = self.expr(body, &switch.test);
        let test = Emitter::end(&mut self.ir, body).temp_with(value);
        let state = SwitchState {
            test,
            is_fallthru,
            continue_inside,
            run_default,
            labels: Vec::new(),
            default: None,
        };
        let outer = self.switch.replace(state);
        let was_switch_innermost = std::mem::replace(&mut self.is_switch_innermost, true);
        if let Some(cases) = &switch.cases {
            self.cases(body, &cases.cases);
        }
        self.ir.emit(body, Inst::Break);
        if let Some(l) = self.innermost_loop {
            let then = self.ir.new_list();
            self.finish_iteration(then, l);
            self.ir.emit(then, Inst::Continue);
            let otherwise = self.ir.new_list();
            self.ir
                .emit(to, Inst::If(continue_inside.into(), then, otherwise));
        }
        self.switch = outer;
        self.is_switch_innermost = was_switch_innermost;
    }

    /// The default case runs if no other case does, also none that stands behind it. So it needs
    /// the labels behind it before it.
    #[doc(alias = "ast_case_statement_list")]
    fn cases(&mut self, to: List, cases: &'a [Case]) {
        let default = self.ir.new_list();
        let after_default = self.ir.new_list();
        for case in cases {
            let list = self.ir.new_list();
            self.case(list, case);
            let has_default = self.switch.as_ref().is_some_and(|s| s.default.is_some());
            let goes_to = if !has_default {
                to
            } else if self.ir.is_empty(default) {
                default
            } else {
                after_default
            };
            self.ir.append_list(goes_to, list);
        }
        let Some(switch) = self.switch.as_ref().filter(|s| s.default.is_some()) else {
            return;
        };
        let (test, run_default) = (switch.test, switch.run_default);
        let values: Vec<_> = switch.labels.iter().map(|label| label.value).collect();
        let is_later_case = hash_order(&values)
            .into_iter()
            .filter(|&label| switch.labels[label].is_after_default)
            .map(|label| {
                let value: Rvalue = if test.ty.base == BaseType::Uint {
                    values[label].into()
                } else {
                    (values[label] as i32).into()
                };
                equal(value, test)
            })
            .reduce(logic_or);
        let value = is_later_case.map_or(Rvalue::from(true), logic_not);
        Emitter::end(&mut self.ir, to).set(run_default, value);
        self.ir.append_list(to, default);
        self.ir.append_list(to, after_default);
    }

    #[doc(alias = "ast_case_statement")]
    fn case(&mut self, to: List, case: &'a Case) {
        for label in &case.labels {
            self.case_label(to, label);
        }
        let Some(is_fallthru) = self.switch.as_ref().map(|switch| switch.is_fallthru) else {
            return;
        };
        let then = self.ir.new_list();
        for statement in &case.statements {
            self.node(then, statement);
        }
        let otherwise = self.ir.new_list();
        self.ir
            .emit(to, Inst::If(is_fallthru.into(), then, otherwise));
    }

    /// The value of a label. Remembers it for the next ones.
    fn label_value(&mut self, to: List, e: &Expr) -> Constant {
        let Some(value) = self.expr(to, e).evaluate(&self.ir) else {
            self.error(
                e.loc,
                "switch statement case label must be a constant expression",
            );
            return Constant::ints(0, 1);
        };
        let Some(switch) = &mut self.switch else {
            return value;
        };
        let bits = value.u32(0);
        if let Some(previous) = switch.labels.iter().find(|label| label.value == bits) {
            let previous = previous.loc;
            self.error(e.loc, "duplicate case value");
            self.error(previous, "this is the previous case label");
        } else {
            switch.labels.push(Label {
                value: bits,
                is_after_default: switch.default.is_some(),
                loc: e.loc,
            });
        }
        value
    }

    #[doc(alias = "ast_case_label")]
    fn case_label(&mut self, to: List, label: &CaseLabel) {
        let value = label.value.as_ref().map(|e| (e, self.label_value(to, e)));
        let Some(switch) = &mut self.switch else {
            return;
        };
        let (is_fallthru, run_default) = (switch.is_fallthru, switch.run_default);
        let Some((e, value)) = value else {
            if let Some(first) = switch.default.replace(label.loc) {
                self.error(label.loc, "multiple default labels in one switch");
                self.error(first, "this is the first default label");
            }
            let value = logic_or(is_fallthru, run_default);
            Emitter::end(&mut self.ir, to).set(is_fallthru, value);
            return;
        };
        let mut value = Rvalue::from(value);
        let mut test = Rvalue::from(switch.test);
        let (ty, test_ty) = (value.ty(), test.ty());
        if ty != test_ty {
            let converts = Type::INT
                .can_implicitly_convert_to(Type::UINT, Some(self.state.conversion_rules()));
            if !ty.is_integer() || !converts {
                self.error(
                    e.loc,
                    format_args!(
                        "type mismatch with switch init-expression and case label ({} != {})",
                        ty.name, test_ty.name
                    ),
                );
            } else {
                let signed = if ty.base == BaseType::Int {
                    &mut value
                } else {
                    &mut test
                };
                if !self.convert_implicitly(Type::UINT, signed) {
                    self.error(e.loc, "implicit type conversion error");
                }
            }
        }
        let value = logic_or(is_fallthru, equal(value, test));
        Emitter::end(&mut self.ir, to).set(is_fallthru, value);
    }
}
