// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use uam_types::{Precision, Type, named_enum};

use crate::Qualifier;

/// A range in the source. Lines and columns count from 1.
#[doc(alias = "YYLTYPE")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loc {
    /// Number of the source string, which `#line` can set.
    pub source: u32,
    pub first_line: u32,
    pub first_column: u32,
    pub last_line: u32,
    pub last_column: u32,
}

impl Loc {
    /// From the start of `begin` to the end of `end`.
    #[doc(alias = "set_location_range")]
    pub fn range(begin: Self, end: Self) -> Self {
        Self {
            last_line: end.last_line,
            last_column: end.last_column,
            ..begin
        }
    }
}

named_enum! {
    /// Operators with one, two or three operands.
    #[doc(alias = "ast_operators")]
    pub enum Op {
        Assign = "assign",
        Plus = "plus",
        Neg = "neg",
        Add = "add",
        Sub = "sub",
        Mul = "mul",
        Div = "div",
        Mod = "mod",
        LeftShift = "lshift",
        RightShift = "rshift",
        Less = "less",
        Greater = "greater",
        LessEqual = "lequal",
        GreaterEqual = "gequal",
        Equal = "equal",
        NotEqual = "nequal",
        BitAnd = "bit_and",
        BitXor = "bit_xor",
        BitOr = "bit_or",
        BitNot = "bit_not",
        LogicAnd = "logic_and",
        LogicXor = "logic_xor",
        LogicOr = "logic_or",
        LogicNot = "logic_not",
        MulAssign = "mul_assign",
        DivAssign = "div_assign",
        ModAssign = "mod_assign",
        AddAssign = "add_assign",
        SubAssign = "sub_assign",
        LeftShiftAssign = "ls_assign",
        RightShiftAssign = "rs_assign",
        AndAssign = "and_assign",
        XorAssign = "xor_assign",
        OrAssign = "or_assign",
        Conditional = "conditional",
        PreInc = "pre_inc",
        PreDec = "pre_dec",
        PostInc = "post_inc",
        PostDec = "post_dec",
        ArrayIndex = "array_index",
    }
}

impl Op {
    pub fn operands(self) -> usize {
        match self {
            Self::Plus
            | Self::Neg
            | Self::BitNot
            | Self::LogicNot
            | Self::PreInc
            | Self::PreDec
            | Self::PostInc
            | Self::PostDec => 1,
            Self::Conditional => 3,
            _ => 2,
        }
    }
}

#[doc(alias = "ast_expression")]
#[derive(Debug)]
pub struct Expr {
    pub loc: Loc,
    pub kind: ExprKind,
    /// Set while the IR is built if the expression is written to.
    pub is_lhs: Cell<bool>,
    /// Why the expression cannot be written to. Set while the IR is built.
    pub non_lvalue_description: Cell<Option<&'static str>>,
}

#[derive(Debug)]
pub enum ExprKind {
    Op(Op, Vec<Expr>),
    #[doc(alias = "ast_field_selection")]
    Field(Box<Expr>, &'static str),
    #[doc(alias = "ast_function_expression")]
    Call(Callee, Vec<Expr>),
    Identifier(&'static str),
    Int(i32),
    Uint(u32),
    /// The bits of the number.
    Float(u32),
    Bool(bool),
    /// The bits of the number.
    Double(u64),
    Int64(i64),
    Uint64(u64),
    Sequence(Vec<Expr>),
    #[doc(alias = "ast_aggregate_initializer")]
    Aggregate {
        items: Vec<Expr>,
        /// Set while the IR is built.
        constructor_type: Cell<Option<Type>>,
    },
    /// The empty brackets of `float a[]`.
    #[doc(alias = "ast_unsized_array_dim")]
    UnsizedDim,
}

/// What stands in front of the parentheses of a call.
#[derive(Debug)]
pub enum Callee {
    /// A constructor.
    Type(Box<TypeSpecifier>),
    Expr(Box<Expr>),
}

impl Expr {
    pub fn new(loc: Loc, kind: ExprKind) -> Self {
        Self {
            loc,
            kind,
            is_lhs: Cell::new(false),
            non_lvalue_description: Cell::new(None),
        }
    }
}

/// The values that one key of a layout qualifier got. They all have to be the same.
#[doc(alias = "ast_layout_expression")]
#[derive(Debug)]
pub struct LayoutExpr {
    pub loc: Loc,
    pub values: RefCell<Vec<Rc<Expr>>>,
}

impl LayoutExpr {
    pub fn new(loc: Loc, value: Expr) -> Self {
        Self {
            loc,
            values: RefCell::new(vec![Rc::new(value)]),
        }
    }

    /// Moves the values of `other` behind the own ones, so `other` is empty for everyone who
    /// shares it.
    #[doc(alias = "merge_qualifier")]
    pub fn merge(&self, other: &Self) {
        let mut moved = other.values.take();
        self.values.borrow_mut().append(&mut moved);
    }
}

#[doc(alias = "ast_array_specifier")]
#[derive(Debug)]
pub struct ArraySpecifier {
    pub loc: Loc,
    pub dimensions: Vec<Expr>,
}

#[doc(alias = "ast_subroutine_list")]
#[derive(Debug)]
pub struct SubroutineList {
    pub loc: Loc,
    pub declarations: Vec<Declaration>,
}

#[doc(alias = "ast_declaration")]
#[derive(Debug)]
pub struct Declaration {
    pub loc: Loc,
    pub identifier: &'static str,
    pub array: Option<Rc<ArraySpecifier>>,
    pub initializer: Option<Expr>,
}

#[doc(alias = "ast_struct_specifier")]
#[derive(Debug)]
pub struct StructSpecifier {
    pub loc: Loc,
    /// Structures without a name get one from the parser.
    pub name: Option<&'static str>,
    pub declarations: Vec<Node>,
    pub is_declaration: bool,
    /// The qualifier of the type around this specifier is the layout of the structure.
    pub has_layout: bool,
    /// Set by the parser and again while the IR is built.
    pub ty: Cell<Option<Type>>,
}

#[doc(alias = "ast_type_specifier")]
#[derive(Debug)]
pub struct TypeSpecifier {
    pub loc: Loc,
    pub ty: Option<Type>,
    pub name: Option<&'static str>,
    pub structure: Option<Box<StructSpecifier>>,
    pub array: Option<Rc<ArraySpecifier>>,
    /// The precision of a statement such as `precision highp float;`.
    pub default_precision: Precision,
}

#[doc(alias = "ast_fully_specified_type")]
#[derive(Debug)]
pub struct FullType {
    pub loc: Loc,
    pub qualifier: Qualifier,
    pub specifier: Option<Box<TypeSpecifier>>,
}

#[doc(alias = "ast_declarator_list")]
#[derive(Debug)]
pub struct DeclaratorList {
    pub loc: Loc,
    /// `None` for `invariant x;` and `precise x;`.
    pub ty: Option<FullType>,
    pub declarations: Vec<Declaration>,
    pub invariant: bool,
    pub precise: bool,
}

#[doc(alias = "ast_parameter_declarator")]
#[derive(Debug)]
pub struct Parameter {
    pub loc: Loc,
    pub ty: Option<FullType>,
    pub identifier: Option<&'static str>,
    pub array: Option<Rc<ArraySpecifier>>,
    pub formal: bool,
    pub is_void: bool,
}

#[doc(alias = "ast_function")]
#[derive(Debug)]
pub struct Function {
    pub loc: Loc,
    pub identifier: &'static str,
    pub return_type: Option<FullType>,
    pub parameters: Vec<Parameter>,
    pub is_definition: bool,
}

#[doc(alias = "ast_compound_statement")]
#[derive(Debug)]
pub struct Compound {
    pub loc: Loc,
    pub new_scope: bool,
    pub statements: Vec<Node>,
}

#[doc(alias = "ast_case_label")]
#[derive(Debug)]
pub struct CaseLabel {
    pub loc: Loc,
    /// `None` for `default:`.
    pub value: Option<Expr>,
}

#[doc(alias = "ast_case_statement")]
#[derive(Debug)]
pub struct Case {
    pub loc: Loc,
    pub labels_loc: Loc,
    pub labels: Vec<CaseLabel>,
    pub statements: Vec<Node>,
}

#[doc(alias = "ast_case_statement_list")]
#[derive(Debug)]
pub struct Cases {
    pub loc: Loc,
    pub cases: Vec<Case>,
}

#[doc(alias = "ast_switch_statement")]
#[derive(Debug)]
pub struct Switch {
    pub loc: Loc,
    pub test: Expr,
    #[doc(alias = "ast_switch_body")]
    pub body_loc: Loc,
    pub cases: Option<Cases>,
}

named_enum! {
    #[doc(alias = "ast_iteration_modes")]
    pub enum LoopMode { For = "for", While = "while", DoWhile = "do_while" }
}

#[doc(alias = "ast_iteration_statement")]
#[derive(Debug)]
pub struct Loop {
    pub loc: Loc,
    pub mode: LoopMode,
    pub init: Option<Box<Node>>,
    pub condition: Option<Box<Node>>,
    pub rest: Option<Expr>,
    pub body: Option<Box<Node>>,
}

named_enum! {
    #[doc(alias = "ast_jump_modes")]
    pub enum JumpMode {
        Continue = "continue",
        Break = "break",
        Return = "return",
        Discard = "discard",
    }
}

#[doc(alias = "ast_interface_block")]
#[derive(Debug)]
pub struct InterfaceBlock {
    pub loc: Loc,
    pub block_name: &'static str,
    pub instance_name: Option<&'static str>,
    pub array: Option<Rc<ArraySpecifier>>,
    pub default_layout: Qualifier,
    pub layout: Qualifier,
    pub declarations: Vec<Node>,
}

/// A declaration or a statement.
#[doc(alias = "ast_node")]
#[derive(Debug)]
pub enum Node {
    /// The condition of a loop.
    Expr(Expr),
    #[doc(alias = "ast_expression_statement")]
    ExprStatement(Loc, Option<Expr>),
    Compound(Compound),
    Declarators(DeclaratorList),
    /// A statement that sets the default precision.
    TypeSpecifier(TypeSpecifier),
    /// A prototype.
    Function(Function),
    #[doc(alias = "ast_function_definition")]
    Definition(Loc, Function, Compound),
    Interface(Box<InterfaceBlock>),
    #[doc(alias = "ast_selection_statement")]
    If(Loc, Expr, Option<Box<Node>>, Option<Box<Node>>),
    Switch(Box<Switch>),
    Loop(Loop),
    #[doc(alias = "ast_jump_statement")]
    Jump(Loc, JumpMode, Option<Expr>),
    #[doc(alias = "ast_tcs_output_layout")]
    TcsOutputLayout(Loc),
    /// Has the OpenGL number of the primitive.
    #[doc(alias = "ast_gs_input_layout")]
    GsInputLayout(Loc, u32),
    #[doc(alias = "ast_cs_input_layout")]
    CsInputLayout(Loc, [Option<Rc<LayoutExpr>>; 3]),
    /// `#pragma warning(on)` or `off`.
    #[doc(alias = "ast_warnings_toggle")]
    Warnings(Loc, bool),
}
