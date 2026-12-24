// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Expressions.

use uam_ast::{Expr, ExprKind, Extension, Loc, Op as AstOp};
use uam_ir::build::{Emitter, binop};
use uam_ir::{Assign, Inst, List, NodeId, Op, Rvalue, VarMode};
use uam_types::{BaseType, Stage, Type};

use crate::Hir;

/// The sign of an operator in messages.
#[doc(alias = "operator_string")]
pub(crate) fn symbol(op: AstOp) -> &'static str {
    use AstOp::*;
    match op {
        Assign => "=",
        Plus | Add => "+",
        Neg | Sub => "-",
        Mul => "*",
        Div => "/",
        Mod => "%",
        LeftShift => "<<",
        RightShift => ">>",
        Less => "<",
        Greater => ">",
        LessEqual => "<=",
        GreaterEqual => ">=",
        Equal => "==",
        NotEqual => "!=",
        BitAnd => "&",
        BitXor => "^",
        BitOr => "|",
        BitNot => "~",
        LogicAnd => "&&",
        LogicXor => "^^",
        LogicOr => "||",
        LogicNot => "!",
        MulAssign => "*=",
        DivAssign => "/=",
        ModAssign => "%=",
        AddAssign => "+=",
        SubAssign => "-=",
        LeftShiftAssign => "<<=",
        RightShiftAssign => ">>=",
        AndAssign => "&=",
        XorAssign => "^=",
        OrAssign => "|=",
        Conditional => "?:",
        PreInc | PostInc => "++",
        PreDec | PostDec => "--",
        ArrayIndex => ".",
    }
}

/// The operation that an operator does with numbers.
fn operation(op: AstOp) -> Op {
    use AstOp::*;
    match op {
        Neg => Op::Neg,
        Add | AddAssign | PreInc | PostInc => Op::Add,
        Sub | SubAssign | PreDec | PostDec => Op::Sub,
        Mul | MulAssign => Op::Mul,
        Div | DivAssign => Op::Div,
        Mod | ModAssign => Op::Mod,
        LeftShift | LeftShiftAssign => Op::Lshift,
        RightShift | RightShiftAssign => Op::Rshift,
        Less | Greater => Op::Less,
        LessEqual | GreaterEqual => Op::Gequal,
        Equal => Op::AllEqual,
        NotEqual => Op::AnyNequal,
        BitAnd | AndAssign => Op::BitAnd,
        BitXor | XorAssign => Op::BitXor,
        BitOr | OrAssign => Op::BitOr,
        BitNot => Op::BitNot,
        LogicAnd => Op::LogicAnd,
        LogicXor => Op::LogicXor,
        LogicOr => Op::LogicOr,
        LogicNot => Op::LogicNot,
        Assign | Plus | Conditional | ArrayIndex => unreachable!("{op:?} is no operation"),
    }
}

/// Marks an expression as something that is written, up to the variable that it is a member of.
pub(crate) fn set_is_lhs(mut e: &Expr) {
    loop {
        match &e.kind {
            ExprKind::Field(of, _) => {
                e.is_lhs.set(true);
                e = of;
            }
            ExprKind::Identifier(_) => return e.is_lhs.set(true),
            _ => return,
        }
    }
}

/// Whether there is a comma operator in the expression.
#[doc(alias = "has_sequence_subexpression")]
pub(crate) fn has_sequence(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(_, operands) | ExprKind::Call(_, operands) => {
            operands.iter().any(has_sequence)
        }
        ExprKind::Sequence(_) => true,
        _ => false,
    }
}

fn one(ty: Type) -> Rvalue {
    match ty.base {
        BaseType::Uint => 1u32.into(),
        BaseType::Int => 1i32.into(),
        BaseType::Uint64 => 1u64.into(),
        BaseType::Int64 => 1i64.into(),
        _ => 1f32.into(),
    }
}

fn find_innermost_array_index(mut value: &Rvalue) -> Option<&Rvalue> {
    let mut last = None;
    loop {
        value = match value {
            Rvalue::Index(i) => {
                last = Some(&*i.index);
                &i.array
            }
            Rvalue::Field(f) => &f.record,
            Rvalue::Swizzle(s) => &s.value,
            _ => return last,
        }
    }
}

/// The value of an expression, and whether there was a message about an error in it already.
type Outcome = (Option<Rvalue>, bool);

/// What an assignment is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Assignment {
    /// Nobody uses the value.
    Statement,
    Value,
    /// The first value of a variable, which others can use.
    Initializer,
}

impl Hir<'_> {
    #[doc(alias = "hir")]
    pub(crate) fn expr(&mut self, to: List, e: &Expr) -> Rvalue {
        self.optional_value(to, e, true).unwrap_or(Rvalue::Error)
    }

    /// Like [`Hir::expr`] for an expression whose value nobody uses.
    #[doc(alias = "hir_no_rvalue")]
    pub(crate) fn expr_statement(&mut self, to: List, e: &Expr) {
        self.optional_value(to, e, false);
    }

    /// Writes a value to a temporary variable and returns the variable.
    pub(crate) fn save(&mut self, to: List, value: Rvalue) -> Rvalue {
        let temp = Emitter::end(&mut self.ir, to).temp(value.ty());
        self.ir
            .emit(to, Inst::Assign(Assign::new(temp, value, None)));
        temp.into()
    }

    /// The value. There may be none for an assignment if it is not `needed`.
    #[doc(alias = "do_hir")]
    fn optional_value(&mut self, to: List, e: &Expr, needed: bool) -> Option<Rvalue> {
        let (value, has_message) = match &e.kind {
            ExprKind::Op(op, operands) => self.operator(to, e, *op, operands, needed),
            ExprKind::Field(of, name) => (Some(self.field(to, e, of, name)), false),
            ExprKind::Call(callee, args) => return Some(self.call(to, e, callee, args)),
            ExprKind::Identifier(name) => self.identifier(e, name),
            ExprKind::Int(value) => (Some((*value).into()), false),
            ExprKind::Uint(value) => (Some((*value).into()), false),
            ExprKind::Float(bits) => (Some(f32::from_bits(*bits).into()), false),
            ExprKind::Bool(value) => (Some((*value).into()), false),
            ExprKind::Double(bits) => (Some(f64::from_bits(*bits).into()), false),
            ExprKind::Int64(value) => (Some((*value).into()), false),
            ExprKind::Uint64(value) => (Some((*value).into()), false),
            ExprKind::Sequence(items) => (self.sequence(to, e, items), true),
            ExprKind::Aggregate {
                items,
                constructor_type,
            } => return Some(self.aggregate(to, e, items, constructor_type.get())),
            // The parser puts these only into the sizes of arrays.
            ExprKind::UnsizedDim => (Some(Rvalue::Error), false),
        };
        if !has_message && value.as_ref().is_some_and(|value| value.ty().is_error()) {
            self.error(e.loc, "type mismatch");
        }
        value
    }

    fn sequence(&mut self, to: List, e: &Expr, items: &[Expr]) -> Option<Rvalue> {
        let mut previous: Option<(Option<NodeId>, Loc)> = None;
        let mut value = None;
        for item in items {
            let last = self.ir.last(to);
            if let Some((previous_last, loc)) = previous
                && previous_last == last
            {
                self.warning(loc, "left-hand operand of comma expression has no effect");
            }
            previous = Some((last, item.loc));
            value = Some(self.expr(to, item));
        }
        debug_assert!(value.is_some(), "empty sequence at {:?}", e.loc);
        value
    }

    fn identifier(&mut self, e: &Expr, name: &str) -> Outcome {
        let var = self.symbols.variable(name).copied().or_else(|| {
            let name = self.subroutine_uniform_name(name);
            self.symbols.variable(&name).copied()
        });
        let Some(var) = var else {
            self.error(e.loc, format_args!("`{name}' undeclared"));
            return (Some(Rvalue::Error), true);
        };
        self.ir[var].data.used = true;
        let data = self.ir[var].data;
        if matches!(data.mode, VarMode::Auto | VarMode::ShaderOut)
            && !e.is_lhs.get()
            && !data.assigned
            && !self.ir[var].name().starts_with("gl_")
        {
            self.warning(e.loc, format_args!("`{name}' used uninitialized"));
        }
        if data.fb_fetch_output
            && data.memory_coherent
            && !self.state.has(Extension::EXT_shader_framebuffer_fetch)
        {
            self.error(
                e.loc,
                "invalid use of framebuffer fetch output not qualified with layout(noncoherent)",
            );
        }
        (Some(self.ir.deref(var).into()), false)
    }

    fn operator(
        &mut self,
        to: List,
        e: &Expr,
        op: AstOp,
        operands: &[Expr],
        needed: bool,
    ) -> Outcome {
        use AstOp::*;
        match (op, operands) {
            (Assign, [target, value]) => {
                set_is_lhs(target);
                let lhs = self.expr(to, target);
                let rhs = self.expr(to, value);
                self.assign(to, target, lhs, rhs, needed)
            }
            (Plus | Neg | BitNot | LogicNot, [operand]) => self.unary(to, e, op, operand),
            (PreInc | PreDec | PostInc | PostDec, [target]) => {
                self.increment(to, e, op, target, needed)
            }
            (LogicAnd | LogicOr | LogicXor, [a, b]) => self.logic(to, op, a, b),
            (
                MulAssign | DivAssign | ModAssign | AddAssign | SubAssign | LeftShiftAssign
                | RightShiftAssign | AndAssign | XorAssign | OrAssign,
                [target, value],
            ) => self.compound_assign(to, e, op, target, value, needed),
            (Conditional, [condition, then, otherwise]) => {
                self.conditional(to, e, condition, then, otherwise)
            }
            (ArrayIndex, [array, index]) => {
                set_is_lhs(array);
                let array = self.expr(to, array);
                let value = self.expr(to, index);
                let result = self.index(array, value, e.loc, index.loc);
                (Some(result), true)
            }
            (_, [a, b]) => self.binary(to, e, op, a, b),
            _ => unreachable!("{op:?} with {} operands", operands.len()),
        }
    }

    fn unary(&mut self, to: List, e: &Expr, op: AstOp, operand: &Expr) -> Outcome {
        if op == AstOp::LogicNot {
            let mut has_message = false;
            let value = self.logic_operand(to, op, operand, "operand", &mut has_message);
            let result = Rvalue::expr(Op::LogicNot, Type::BOOL, vec![value]);
            return (Some(result), has_message);
        }
        let value = self.expr(to, operand);
        if op == AstOp::BitNot {
            let mut has_message = !self.state.check_bitwise_operations_allowed(e.loc);
            if !value.ty().is_integer_32_64() {
                self.error(e.loc, "operand of `~' must be an integer");
                has_message = true;
            }
            let ty = if has_message { Type::ERROR } else { value.ty() };
            return (Some(Rvalue::expr(Op::BitNot, ty, vec![value])), has_message);
        }
        let ty = self.unary_result_type(value.ty(), e.loc);
        let result = if op == AstOp::Plus {
            value
        } else {
            Rvalue::expr(Op::Neg, ty, vec![value])
        };
        (Some(result), ty.is_error())
    }

    fn binary(&mut self, to: List, e: &Expr, op: AstOp, a: &Expr, b: &Expr) -> Outcome {
        use AstOp::*;
        let mut has_message = matches!(op, LeftShift | RightShift)
            && !self.state.check_bitwise_operations_allowed(e.loc);
        let mut a = self.expr(to, a);
        let mut b = self.expr(to, b);
        let ty = match op {
            Add | Sub | Mul | Div => self.arithmetic_result_type(&mut a, &mut b, op == Mul, e.loc),
            Mod => self.modulus_result_type(&mut a, &mut b, e.loc),
            LeftShift | RightShift => self.shift_result_type(a.ty(), b.ty(), op, e.loc),
            Less | Greater | LessEqual | GreaterEqual => {
                self.relational_result_type(&mut a, &mut b, e.loc)
            }
            Equal | NotEqual => return self.equality(e, op, a, b),
            _ => self.bit_logic_result_type(&mut a, &mut b, op, e.loc),
        };
        // The original complains a second time about shifts and operations with bits.
        has_message = match op {
            LeftShift | RightShift | BitAnd | BitXor | BitOr => {
                a.ty().is_error() || b.ty().is_error()
            }
            _ => has_message || ty.is_error(),
        };
        if matches!(op, Greater | LessEqual) {
            std::mem::swap(&mut a, &mut b);
        }
        let result = Rvalue::expr(operation(op), ty, vec![a, b]);
        (Some(result), has_message)
    }

    fn equality(&mut self, e: &Expr, op: AstOp, mut a: Rvalue, mut b: Rvalue) -> Outcome {
        let name = symbol(op);
        let either = |test: fn(Type) -> bool, a: &Rvalue, b: &Rvalue| test(a.ty()) || test(b.ty());
        let fits = if either(Type::is_void, &a, &b) {
            self.error(
                e.loc,
                format_args!(
                    "`{name}':  wrong operand types: no operation `{name}' exists that takes a \
                     left-hand operand of type 'void' or a right operand of type 'void'"
                ),
            );
            false
        } else if !self.convert_either(&mut a, &mut b) || a.ty() != b.ty() {
            self.error(
                e.loc,
                format_args!("operands of `{name}' must have the same type"),
            );
            false
        } else if either(Type::is_array, &a, &b)
            && !self
                .state
                .check_version(120, 300, e.loc, "array comparisons forbidden")
        {
            false
        } else if either(Type::contains_subroutine, &a, &b) {
            self.error(e.loc, "subroutine comparisons forbidden");
            false
        } else if either(Type::contains_opaque, &a, &b) {
            self.error(e.loc, "opaque type comparisons forbidden");
            false
        } else if !can_be_compared(&a, &b) {
            self.error(
                e.loc,
                format_args!("operands of `{name}' are too large to be compared"),
            );
            false
        } else {
            true
        };
        if !fits {
            return (Some(false.into()), true);
        }
        (Some(self.compare(operation(op), a, b)), false)
    }

    /// Compares two values of the same type. Each member and each element is compared alone.
    #[doc(alias = "do_comparison")]
    pub(crate) fn compare(&mut self, op: Op, a: Rvalue, b: Rvalue) -> Rvalue {
        let ty = a.ty();
        let join = if op == Op::AllEqual {
            Op::LogicAnd
        } else {
            Op::LogicOr
        };
        let mut result = None;
        let mut add = |part| {
            result = Some(match result.take() {
                Some(result) => binop(join, result, part),
                None => part,
            });
        };
        if ty.is_array() {
            for i in 0..ty.length {
                let (a, b) = (self.part(&a, i), self.part(&b, i));
                add(self.compare(op, a, b));
            }
            self.mark_whole_array_access(&a);
            self.mark_whole_array_access(&b);
        } else if ty.is_record() {
            for i in 0..ty.members().len() as u32 {
                let (a, b) = (self.part(&a, i), self.part(&b, i));
                add(self.compare(op, a, b));
            }
        } else if ty.is_numeric() || ty.is_boolean() {
            return binop(op, a, b);
        }
        result.unwrap_or_else(|| true.into())
    }

    /// An element of an array or a member of a structure. Copies of a whole constant for each of
    /// them would need too much memory.
    fn part(&mut self, value: &Rvalue, i: u32) -> Rvalue {
        let constant = value.as_constant();
        if let Some(part) = constant.and_then(|c| c.elements.get(i as usize)) {
            return part.clone().into();
        }
        let copy = self.ir.copy_value(value);
        match value.ty().members().get(i as usize) {
            Some(member) => Rvalue::field(copy, member.name),
            None => Rvalue::index(copy, i),
        }
    }

    /// An operand that has to be a scalar `bool`. `name` says which one it is.
    #[doc(alias = "get_scalar_boolean_operand")]
    fn logic_operand(
        &mut self,
        to: List,
        op: AstOp,
        operand: &Expr,
        name: &str,
        has_message: &mut bool,
    ) -> Rvalue {
        let value = self.expr(to, operand);
        if value.ty() == Type::BOOL {
            return value;
        }
        if !*has_message {
            let op = symbol(op);
            self.error(
                operand.loc,
                format_args!("{name} of `{op}' must be scalar boolean"),
            );
            *has_message = true;
        }
        true.into()
    }

    fn logic(&mut self, to: List, op: AstOp, a: &Expr, b: &Expr) -> Outcome {
        let mut has_message = false;
        let a = self.logic_operand(to, op, a, "LHS", &mut has_message);
        if op == AstOp::LogicXor {
            let b = self.logic_operand(to, op, b, "RHS", &mut has_message);
            return (Some(binop(Op::LogicXor, a, b)), has_message);
        }
        // The right side only runs if the left side does not decide.
        let instructions = self.ir.new_list();
        let b = self.logic_operand(instructions, op, b, "RHS", &mut has_message);
        if self.ir.is_empty(instructions) {
            return (Some(binop(operation(op), a, b)), has_message);
        }
        let result = Emitter::end(&mut self.ir, to).temp(Type::BOOL);
        let decided = self.ir.new_list();
        let set = |value: Rvalue| Inst::Assign(uam_ir::Assign::new(result, value, None));
        self.ir.emit(instructions, set(b));
        self.ir.emit(decided, set((op == AstOp::LogicOr).into()));
        let (then, otherwise) = if op == AstOp::LogicOr {
            (decided, instructions)
        } else {
            (instructions, decided)
        };
        self.ir.emit(to, Inst::If(a, then, otherwise));
        (Some(result.into()), has_message)
    }

    fn conditional(
        &mut self,
        to: List,
        e: &Expr,
        condition: &Expr,
        then: &Expr,
        otherwise: &Expr,
    ) -> Outcome {
        let mut has_message = false;
        let condition = self.logic_operand(
            to,
            AstOp::Conditional,
            condition,
            "condition",
            &mut has_message,
        );
        let then_loc = then.loc;
        let (then_list, else_list) = (self.ir.new_list(), self.ir.new_list());
        let mut then = self.expr(then_list, then);
        let mut otherwise = self.expr(else_list, otherwise);
        let ty = if self.convert_either(&mut then, &mut otherwise) && then.ty() == otherwise.ty() {
            then.ty()
        } else {
            self.error(
                then_loc,
                "second and third operands of ?: operator must have matching types",
            );
            has_message = true;
            Type::ERROR
        };
        if ty.is_array()
            && !self.state.check_version(
                120,
                300,
                e.loc,
                "second and third operands of ?: operator cannot be arrays",
            )
        {
            has_message = true;
        }
        if ty.contains_opaque()
            && !(self.state.has_bindless() && (ty.is_image() || ty.is_sampler()))
        {
            self.error(
                e.loc,
                format_args!(
                    "variables of type {} cannot be operands of the ?: operator",
                    ty.name
                ),
            );
            has_message = true;
        }
        if self.ir.is_empty(then_list)
            && self.ir.is_empty(else_list)
            && let Some(condition) = condition.evaluate(&self.ir)
        {
            let result = if condition.bool(0) { then } else { otherwise };
            return (Some(result), has_message);
        }
        if ty.is_array() {
            self.mark_whole_array_access(&then);
            self.mark_whole_array_access(&otherwise);
        }
        let result = Emitter::end(&mut self.ir, to).temp(ty);
        self.ir.emit(to, Inst::If(condition, then_list, else_list));
        for (list, value) in [(then_list, then), (else_list, otherwise)] {
            self.ir
                .emit(list, Inst::Assign(Assign::new(result, value, None)));
        }
        (Some(result.into()), has_message)
    }

    fn compound_assign(
        &mut self,
        to: List,
        e: &Expr,
        op: AstOp,
        target: &Expr,
        value: &Expr,
        needed: bool,
    ) -> Outcome {
        use AstOp::*;
        set_is_lhs(target);
        let mut a = self.expr(to, target);
        let mut b = self.expr(to, value);
        let target_ty = a.ty();
        let mut ty = match op {
            LeftShiftAssign | RightShiftAssign => self.shift_result_type(a.ty(), b.ty(), op, e.loc),
            ModAssign => self.modulus_result_type(&mut a, &mut b, e.loc),
            AndAssign | XorAssign | OrAssign => {
                self.bit_logic_result_type(&mut a, &mut b, op, e.loc)
            }
            _ if a.ty().is_error() || b.ty().is_error() => return (None, false),
            _ => self.arithmetic_result_type(&mut a, &mut b, op == MulAssign, e.loc),
        };
        if ty != target_ty && !matches!(op, LeftShiftAssign | RightShiftAssign) {
            self.error(
                e.loc,
                format_args!(
                    "could not implicitly convert {} to {}",
                    ty.name, target_ty.name
                ),
            );
            ty = Type::ERROR;
        }
        let lhs = self.ir.copy_value(&a);
        let rhs = Rvalue::expr(operation(op), ty, vec![a, b]);
        self.assign(to, target, lhs, rhs, needed)
    }

    fn increment(&mut self, to: List, e: &Expr, op: AstOp, target: &Expr, needed: bool) -> Outcome {
        let is_post = matches!(op, AstOp::PostInc | AstOp::PostDec);
        e.non_lvalue_description.set(Some(match op {
            AstOp::PreInc => "pre-increment operation",
            AstOp::PreDec => "pre-decrement operation",
            AstOp::PostInc => "post-increment operation",
            _ => "post-decrement operation",
        }));
        let mut a = self.expr(to, target);
        let mut b = one(a.ty());
        if is_post && a.ty().is_error() {
            return (Some(Rvalue::Error), true);
        }
        let ty = self.arithmetic_result_type(&mut a, &mut b, false, e.loc);
        let lhs = self.ir.copy_value(&a);
        let old = is_post.then(|| {
            let value = self.ir.copy_value(&a);
            self.save(to, value)
        });
        let rhs = Rvalue::expr(operation(op), ty, vec![a, b]);
        let (value, has_message) = self.assign(to, target, lhs, rhs, needed && !is_post);
        (old.or(value), has_message)
    }

    /// Assigns to the value of an expression.
    fn assign(
        &mut self,
        to: List,
        target: &Expr,
        lhs: Rvalue,
        rhs: Rvalue,
        needed: bool,
    ) -> Outcome {
        let description = target.non_lvalue_description.get();
        let kind = if needed {
            Assignment::Value
        } else {
            Assignment::Statement
        };
        self.do_assignment(to, description, lhs, rhs, kind, target.loc)
    }

    /// Converts a value to the type of what it is assigned to. Gives nothing and adds a message if
    /// that is not possible.
    pub(crate) fn validate_assignment(
        &mut self,
        loc: Loc,
        lhs: &Rvalue,
        mut rhs: Rvalue,
        is_initializer: bool,
    ) -> Option<Rvalue> {
        if rhs.ty().is_error() {
            return Some(rhs);
        }
        if self.state.stage == Stage::TessCtrl
            && !lhs.ty().is_error()
            && let Some(var) = lhs.variable_referenced()
            && self.ir[var].data.mode == VarMode::ShaderOut
            && !self.ir[var].data.patch
        {
            let index = find_innermost_array_index(lhs).and_then(Rvalue::variable_referenced);
            if index.is_none_or(|index| self.ir[index].name() != "gl_InvocationID") {
                self.error(
                    loc,
                    "Tessellation control shader outputs can only be indexed by gl_InvocationID",
                );
                return None;
            }
        }
        let ty = lhs.ty();
        if rhs.ty() == ty {
            return Some(rhs);
        }
        if fits_unsized(ty, rhs.ty()) {
            if !is_initializer {
                self.error(loc, "implicitly sized arrays cannot be assigned");
                return None;
            }
            if rhs.ty().scalar_type() == ty.scalar_type() {
                return Some(rhs);
            }
        }
        if self.convert_implicitly(ty, &mut rhs) && rhs.ty() == ty {
            return Some(rhs);
        }
        self.error(
            loc,
            format_args!(
                "{} of type {} cannot be assigned to variable of type {}",
                if is_initializer {
                    "initializer"
                } else {
                    "value"
                },
                rhs.ty().name,
                ty.name
            ),
        );
        None
    }

    /// `non_lvalue_description` tells why the left side cannot be written to.
    pub(crate) fn do_assignment(
        &mut self,
        to: List,
        non_lvalue_description: Option<&str>,
        mut lhs: Rvalue,
        rhs: Rvalue,
        kind: Assignment,
        loc: Loc,
    ) -> Outcome {
        let needed = kind != Assignment::Statement;
        let is_initializer = kind == Assignment::Initializer;
        let mut has_message = lhs.ty().is_error() || rhs.ty().is_error();
        let var = lhs.variable_referenced();
        if let Some(var) = var {
            self.ir[var].data.assigned = true;
        }
        let is_read_only = |data: &uam_ir::VarData| {
            data.read_only || data.mode == VarMode::ShaderStorage && data.memory_read_only
        };
        if has_message {
        } else if let Some(description) = non_lvalue_description {
            self.error(loc, format_args!("assignment to {description}"));
            has_message = true;
        } else if let Some(var) = var.filter(|&var| is_read_only(&self.ir[var].data)) {
            let name = self.ir[var].name();
            self.error(
                loc,
                format_args!("assignment to read-only variable '{name}'"),
            );
            has_message = true;
        } else if lhs.ty().is_array()
            && !self
                .state
                .check_version(120, 300, loc, "whole array assignment forbidden")
        {
            has_message = true;
        } else if !lhs.is_lvalue(&self.ir, self.state.has_bindless()) {
            self.error(loc, "non-lvalue in assignment");
            has_message = true;
        }

        let rhs = self.validate_assignment(loc, &lhs, rhs, is_initializer);
        if let Some(rhs) = &rhs {
            if lhs.ty().is_unsized_array()
                && let Some(var) = var
            {
                self.set_array_size(&mut lhs, var, rhs.ty().array_size(), loc);
            }
            if lhs.ty().is_array() {
                self.mark_whole_array_access(rhs);
                self.mark_whole_array_access(&lhs);
            }
        }
        let Some(rhs) = rhs.filter(|_| !has_message) else {
            return (needed.then_some(Rvalue::Error), true);
        };
        if !needed {
            self.ir.emit(to, Inst::Assign(Assign::new(lhs, rhs, None)));
            return (None, false);
        }
        let mut to = Emitter::end(&mut self.ir, to);
        let temp = to.temp(rhs.ty());
        to.set(temp, rhs);
        to.emit(Inst::Assign(Assign::new(lhs, temp, None)));
        (Some(temp.into()), false)
    }

    /// An array without a size gets the one of its first value.
    fn set_array_size(&mut self, lhs: &mut Rvalue, var: uam_ir::VarId, size: i32, loc: Loc) {
        let Some(element) = lhs.ty().element() else {
            return;
        };
        let access = self.ir[var].data.max_array_access;
        if access >= size {
            self.error(
                loc,
                format_args!(
                    "array size must be > {} due to previous access",
                    access as u32
                ),
            );
        }
        let new = Type::array(element, size as u32);
        self.ir[var].ty = new;
        match lhs {
            Rvalue::Var(d) => d.ty = new,
            Rvalue::Index(i) => i.ty = new,
            Rvalue::Field(f) => f.ty = new,
            _ => {}
        }
    }
}

/// Whether both are arrays that only differ in sizes that `to` does not have.
fn fits_unsized(mut to: Type, mut from: Type) -> bool {
    let mut is_unsized = false;
    while let Some(to_element) = to.element() {
        if from == to {
            break;
        }
        let Some(from_element) = from.element() else {
            return false;
        };
        if to.length != from.length {
            if !to.is_unsized_array() {
                return false;
            }
            is_unsized = true;
        }
        (to, from) = (to_element, from_element);
    }
    is_unsized
}

/// Whether the comparison of each member and each element ends in reasonable time and memory. The
/// original does not for sizes above these.
fn can_be_compared(a: &Rvalue, b: &Rvalue) -> bool {
    const MAX_PARTS: usize = 1 << 15;
    // In the units of `Ir::is_too_large`.
    const MAX_SIZE: usize = 22 << 20;
    let copied = |value: &Rvalue| value.as_constant().map_or(value.size(), |_| 1);
    let parts = parts(a.ty());
    parts <= MAX_PARTS && parts * (copied(a) + copied(b)) <= MAX_SIZE
}

/// How many scalars, vectors and matrices a type has.
fn parts(ty: Type) -> usize {
    if let Some(element) = ty.element() {
        parts(element).saturating_mul(ty.length as usize)
    } else if ty.is_record() {
        let members = ty.members().iter();
        members.fold(0, |sum: usize, m| sum.saturating_add(parts(m.ty)))
    } else {
        1
    }
}
