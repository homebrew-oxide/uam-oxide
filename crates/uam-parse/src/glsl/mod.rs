// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

//! The parser of the language itself.

mod constant;
mod keyword;
mod layout;
mod lexer;
mod qualifier;

use std::cell::Cell;
use std::rc::Rc;

use uam_ast::*;
use uam_types::{Precision, Stage, Type};

use self::Parser as Actions;
use self::lexer::Lexer;
use self::qualifier::{Merge, flag, set_out_defaults, subroutines};
use crate::directive;
use crate::lr::{self, Abort, Rule, Tables};

include!(concat!(env!("OUT_DIR"), "/glsl.rs"));

#[derive(Debug)]
pub enum Value {
    None,
    Type(Type),
    Name(&'static str),
    Int(i32),
    Constant(ExprKind),
    Expr(Expr),
    Op(Op),
    Precision(Precision),
    Qualifier(Box<Qualifier>),
    Subroutines(Vec<Declaration>),
    Array(ArraySpecifier),
    Specifier(Box<TypeSpecifier>),
    FullType(Box<FullType>),
    Struct(Box<StructSpecifier>),
    Function(Box<Function>),
    Parameter(Box<Parameter>),
    Declaration(Declaration),
    Declarations(Vec<Declaration>),
    Declarators(Box<DeclaratorList>),
    Node(Box<Node>),
    Nodes(Vec<Node>),
    Option(Option<Box<Node>>),
    Compound(Compound),
    /// What follows the condition of an `if`.
    Branches((Box<Node>, Option<Box<Node>>)),
    /// The condition of a `for` loop and what follows it.
    Test((Option<Box<Node>>, Option<Expr>)),
    SwitchBody((Loc, Option<Cases>)),
    CaseLabel(CaseLabel),
    CaseLabels((Loc, Vec<CaseLabel>)),
    Case(Case),
    Cases(Cases),
    Block(Box<InterfaceBlock>),
    Instance(Option<Instance>),
}

/// The name of an interface block and its array sizes.
type Instance = (Loc, &'static str, Option<ArraySpecifier>);

fn take(values: &mut Vec<Value>) -> Value {
    values.pop().unwrap_or(Value::None)
}

pub struct Parser<'a> {
    state: State,
    /// The lexer asks whether a name is a type. Nothing else about the names matters yet.
    symbols: SymbolTable<(), ()>,
    lexer: Lexer<'a>,
}

/// Reads a shader behind the preprocessor. The reason for a failure is in the state.
#[doc(alias = "_mesa_glsl_parse")]
pub fn parse(state: State, text: &[u8]) -> State {
    let mut parser = Parser {
        state,
        symbols: SymbolTable::new(),
        lexer: Lexer::new(text),
    };
    let _ = lr::parse(&mut parser);
    parser.state
}

impl lr::Parser for Parser<'_> {
    type Value = Value;
    const TABLES: &'static Tables = &TABLES;

    fn next_token(&mut self) -> (u16, Value) {
        self.lexer.next(&mut self.state, &self.symbols)
    }

    fn loc(&self) -> Loc {
        self.lexer.loc
    }

    fn reduce(&mut self, rule: u16, values: &mut Vec<Value>, locs: &[Loc]) -> Result<Value, Abort> {
        reduce(self, rule, values, locs)
    }

    fn syntax_error(&mut self, message: &str) {
        self.state.error(self.lexer.loc, message);
    }
}

fn operation(begin: Loc, end: Loc, op: Op, operands: Vec<Expr>) -> Expr {
    Expr::new(Loc::range(begin, end), ExprKind::Op(op, operands))
}

/// Adds an argument to a call.
fn argument(loc: Loc, mut call: Expr, argument: Expr) -> Expr {
    call.loc = loc;
    add_item(call, argument)
}

fn sequence(loc: Loc, first: Expr, next: Expr) -> Expr {
    if matches!(first.kind, ExprKind::Sequence(_)) {
        return add_item(first, next);
    }
    Expr::new(loc, ExprKind::Sequence(vec![first, next]))
}

fn add_item(mut list: Expr, item: Expr) -> Expr {
    if let ExprKind::Call(_, items)
    | ExprKind::Sequence(items)
    | ExprKind::Aggregate { items, .. } = &mut list.kind
    {
        items.push(item);
    }
    list
}

fn unsized_dimension() -> Expr {
    Expr::new(Loc::default(), ExprKind::UnsizedDim)
}

fn array(begin: Loc, end: Loc, dimension: Expr) -> ArraySpecifier {
    ArraySpecifier {
        loc: Loc::range(begin, end),
        dimensions: vec![dimension],
    }
}

fn specifier(
    loc: Loc,
    name: &'static str,
    ty: Option<Type>,
    structure: Option<Box<StructSpecifier>>,
) -> Box<TypeSpecifier> {
    Box::new(TypeSpecifier {
        loc,
        ty,
        name: Some(name),
        structure,
        array: None,
        default_precision: Precision::None,
    })
}

fn structure(loc: Loc, name: &'static str, declarations: Vec<Node>) -> Box<StructSpecifier> {
    Box::new(StructSpecifier {
        loc,
        name: Some(name),
        declarations,
        is_declaration: true,
        has_layout: false,
        ty: Cell::new(None),
    })
}

fn full_type(loc: Loc, qualifier: Box<Qualifier>, specifier: Box<TypeSpecifier>) -> Box<FullType> {
    Box::new(FullType {
        loc,
        qualifier: *qualifier,
        specifier: Some(specifier),
    })
}

fn declaration(
    loc: Loc,
    identifier: &'static str,
    array: Option<ArraySpecifier>,
    initializer: Option<Expr>,
) -> Declaration {
    Declaration {
        loc,
        identifier,
        array: array.map(Rc::new),
        initializer,
    }
}

fn declarators(loc: Loc, ty: Option<Box<FullType>>) -> Box<DeclaratorList> {
    Box::new(DeclaratorList {
        loc,
        ty: ty.map(|ty| *ty),
        declarations: Vec::new(),
        invariant: false,
        precise: false,
    })
}

/// `invariant x` or `precise x`.
fn redeclaration(
    begin: Loc,
    name: &'static str,
    name_loc: Loc,
    invariant: bool,
) -> Box<DeclaratorList> {
    let mut list = declarators(Loc::range(begin, name_loc), None);
    list.invariant = invariant;
    list.precise = !invariant;
    list.declarations
        .push(declaration(name_loc, name, None, None));
    list
}

fn condition(loc: Loc, ty: Box<FullType>, declaration: Declaration) -> Box<Node> {
    let mut list = declarators(loc, Some(ty));
    list.declarations.push(declaration);
    Box::new(Node::Declarators(*list))
}

fn compound(loc: Loc, new_scope: bool, statements: Vec<Node>) -> Compound {
    Compound {
        loc,
        new_scope,
        statements,
    }
}

fn switch(loc: Loc, test: Expr, (body_loc, cases): (Loc, Option<Cases>)) -> Box<Node> {
    Box::new(Node::Switch(Box::new(Switch {
        loc,
        test,
        body_loc,
        cases,
    })))
}

fn iteration(
    loc: Loc,
    mode: LoopMode,
    init: Option<Box<Node>>,
    (condition, rest): (Option<Box<Node>>, Option<Expr>),
    body: Box<Node>,
) -> Box<Node> {
    Box::new(Node::Loop(Loop {
        loc,
        mode,
        init,
        condition,
        rest,
        body: Some(body),
    }))
}

impl Parser<'_> {
    fn fail<T>(&mut self, loc: Loc, message: impl std::fmt::Display) -> Result<T, Abort> {
        self.state.error(loc, message);
        Err(Abort)
    }

    fn version(
        &mut self,
        loc: Loc,
        number: i32,
        profile: Option<&'static str>,
    ) -> Result<(), Abort> {
        directive::version(&mut self.state, loc, number, profile);
        if self.state.error { Err(Abort) } else { Ok(()) }
    }

    fn extension(&mut self, name: (&str, Loc), behavior: (&str, Loc)) -> Result<(), Abort> {
        let done = directive::extension(&mut self.state, name, behavior);
        if done { Ok(()) } else { Err(Abort) }
    }

    fn late_extension(&mut self, loc: Loc) -> Result<(), Abort> {
        let message = "#extension directive is not allowed in the middle of a shader";
        self.fail(loc, message)
    }

    /// `#pragma STDGL invariant(all)`
    fn invariant_all(&mut self, loc: Loc) {
        let state = &mut self.state;
        if state.is_version(120, 300) && state.stage == Stage::Fragment {
            let message = "pragma `invariant(all)' cannot be used in a fragment shader.";
            state.error(loc, message);
        } else if !state.is_version(120, 100) {
            let message = format!(
                "pragma `invariant(all)' not supported in {} (GLSL ES 1.00 or GLSL 1.20 required)",
                state.version()
            );
            state.warning(loc, message);
        } else {
            state.all_invariant = true;
        }
    }

    fn function_header(
        &mut self,
        return_type: Box<FullType>,
        identifier: &'static str,
        loc: Loc,
    ) -> Box<Function> {
        if return_type.qualifier.is_subroutine_decl() {
            let ty = Type::subroutine_instance(identifier);
            self.symbols.add_type(identifier, ty);
        } else {
            self.symbols.add_function(identifier, ());
        }
        self.symbols.push_scope();
        Box::new(Function {
            loc,
            identifier,
            return_type: Some(*return_type),
            parameters: Vec::new(),
            is_definition: false,
        })
    }

    fn parameter(
        &mut self,
        loc: Loc,
        specifier: Box<TypeSpecifier>,
        type_loc: Loc,
        name: &'static str,
        array: Option<ArraySpecifier>,
    ) -> Box<Parameter> {
        self.symbols.add_variable(name, ());
        Box::new(Parameter {
            loc,
            ty: Some(*full_type(type_loc, Box::default(), specifier)),
            identifier: Some(name),
            array: array.map(Rc::new),
            formal: false,
            is_void: false,
        })
    }

    fn parameter_layout(&mut self, loc: Loc) -> Result<Box<Parameter>, Abort> {
        self.fail(loc, "is is not allowed on function parameter")
    }

    fn qualified_parameter(
        &mut self,
        loc: Loc,
        mut qualifier: Box<Qualifier>,
        mut parameter: Box<Parameter>,
    ) -> Box<Parameter> {
        self.push_to_global(loc, &mut qualifier);
        if let Some(ty) = &mut parameter.ty {
            ty.qualifier = *qualifier;
        }
        parameter
    }

    fn unnamed_parameter(
        &mut self,
        (begin, loc): (Loc, Loc),
        mut qualifier: Box<Qualifier>,
        specifier: Box<TypeSpecifier>,
    ) -> Box<Parameter> {
        self.push_to_global(begin, &mut qualifier);
        Box::new(Parameter {
            loc,
            ty: Some(*full_type(Loc::range(begin, loc), qualifier, specifier)),
            identifier: None,
            array: None,
            formal: false,
            is_void: false,
        })
    }

    /// Adds a variable to the list and to the names.
    fn add_declaration(
        &mut self,
        mut list: Box<DeclaratorList>,
        loc: Loc,
        name: &'static str,
        array: Option<ArraySpecifier>,
        initializer: Option<Expr>,
    ) -> Box<DeclaratorList> {
        list.declarations
            .push(declaration(loc, name, array, initializer));
        self.symbols.add_variable(name, ());
        list
    }

    fn qualified_type(
        &mut self,
        (begin, end): (Loc, Loc),
        mut qualifier: Box<Qualifier>,
        mut specifier: Box<TypeSpecifier>,
    ) -> Box<FullType> {
        self.push_to_global(begin, &mut qualifier);
        if let Some(structure) = &mut specifier.structure {
            structure.has_layout = true;
        }
        full_type(Loc::range(begin, end), qualifier, specifier)
    }

    fn add_dimension(
        &mut self,
        loc: Loc,
        mut array: ArraySpecifier,
        dimension: Expr,
    ) -> ArraySpecifier {
        if self.state.check_arrays_of_arrays_allowed(loc) {
            array.dimensions.push(dimension);
        }
        array
    }

    fn struct_declaration(
        &mut self,
        (begin, loc): (Loc, Loc),
        mut ty: Box<FullType>,
        declarations: Vec<Declaration>,
    ) -> Box<Node> {
        ty.loc = begin;
        let image_qualifiers = Flags::COHERENT
            | Flags::VOLATILE
            | Flags::RESTRICT
            | Flags::READ_ONLY
            | Flags::WRITE_ONLY
            | Flags::EXPLICIT_IMAGE_FORMAT;
        let flags = ty.qualifier.flags;
        if self.state.has_bindless() {
            if !(flags & !image_qualifiers).is_empty() {
                let message =
                    "only precision and image qualifiers may be applied to structure members";
                self.state.error(begin, message);
            }
        } else if !flags.is_empty() {
            let message = "only precision qualifiers may be applied to structure members";
            self.state.error(begin, message);
        }
        members(loc, ty, declarations)
    }

    fn member_declaration(
        &mut self,
        (begin, loc): (Loc, Loc),
        mut ty: Box<FullType>,
        declarations: Vec<Declaration>,
    ) -> Box<Node> {
        ty.loc = begin;
        for (flag, word) in [(Flags::ATTRIBUTE, "attribute"), (Flags::VARYING, "varying")] {
            if ty.qualifier.has(flag) {
                self.state.error(
                    begin,
                    format_args!("keyword '{word}' cannot be used with interface block member"),
                );
                break;
            }
        }
        members(loc, ty, declarations)
    }

    fn basic_block(
        &mut self,
        loc: Loc,
        qualifier: Qualifier,
        block_name: &'static str,
        mut declarations: Vec<Node>,
        instance: Option<Instance>,
    ) -> Box<InterfaceBlock> {
        let default_layout = if qualifier.has(Flags::UNIFORM) {
            self.state.default_uniform_qualifier.clone()
        } else if qualifier.has(Flags::BUFFER) {
            self.state.default_shader_storage_qualifier.clone()
        } else {
            Qualifier::default()
        };
        declarations.reverse();
        let (block_loc, instance_name, array) = match instance {
            Some((loc, name, array)) => (loc, Some(name), array.map(Rc::new)),
            None => Default::default(),
        };
        let mut block = Box::new(InterfaceBlock {
            loc: block_loc,
            block_name,
            instance_name,
            array,
            default_layout,
            layout: Qualifier::default(),
            declarations,
        });
        self.check_block(loc, &mut block, qualifier.flags);
        block
    }

    /// `flags` say what kind of block it is.
    #[doc(alias = "_mesa_ast_process_interface_block")]
    fn check_block(&mut self, loc: Loc, block: &mut InterfaceBlock, flags: Flags) {
        let state = &mut self.state;
        let (allowed, extension, message) = if flags.has(Flags::BUFFER) {
            (
                state.has_shader_storage_buffer_objects(),
                Some(Extension::ARB_shader_storage_buffer_object),
                "#version 430 / GL_ARB_shader_storage_buffer_object required for defining shader \
                 storage blocks",
            )
        } else if flags.has(Flags::UNIFORM) {
            (
                state.has_uniform_buffer_objects(),
                Some(Extension::ARB_uniform_buffer_object),
                "#version 140 / GL_ARB_uniform_buffer_object required for defining uniform blocks",
            )
        } else {
            let message = if state.es_shader {
                "GL_OES_shader_io_blocks or #version 320 required for using interface blocks"
            } else {
                "#version 150 required for using interface blocks"
            };
            (state.has_shader_io_blocks(), None, message)
        };
        if !allowed {
            state.error(loc, message);
        } else if extension.is_some_and(|extension| state.extensions.warns(extension)) {
            state.warning(loc, message);
        }

        if state.stage == Stage::Vertex && flags.has(Flags::IN) {
            let message = "`in' interface block is not allowed for a vertex shader";
            state.error(loc, message);
        } else if state.stage == Stage::Fragment && flags.has(Flags::OUT) {
            let message = "`out' interface block is not allowed for a fragment shader";
            state.error(loc, message);
        }
        if block.instance_name.is_some() {
            let problem = "interface blocks with an instance name are not allowed";
            state.check_version(150, 300, loc, problem);
        }

        block.default_layout.flags |= flags;
        if flags.has(Flags::OUT) {
            set_out_defaults(state, &mut block.default_layout);
        }

        let kinds = Flags::UNIFORM | Flags::IN | Flags::OUT | Flags::BUFFER | Flags::PATCH;
        for member in &mut block.declarations {
            let Node::Declarators(DeclaratorList { ty: Some(ty), .. }) = member else {
                continue;
            };
            let own = ty.qualifier.flags & kinds;
            if own.is_empty() {
                ty.qualifier.flags |= flags;
            } else if own != flags {
                let message = "uniform/in/out qualifier on interface block member does not match \
                               the interface block";
                state.error(loc, message);
            }
            if !flags.has(Flags::IN | Flags::OUT) && ty.qualifier.has(Flags::INVARIANT) {
                let message = "invariant qualifiers can be used only in interface block members \
                               for shader inputs or outputs";
                state.error(loc, message);
            }
        }
    }

    fn block_layout(
        &mut self,
        loc: Loc,
        mut layout: Box<Qualifier>,
        mut block: Box<InterfaceBlock>,
    ) -> Result<Box<InterfaceBlock>, Abort> {
        let how = Merge::layouts_if(block.layout.has_layout());
        self.merge(loc, &mut layout, &block.layout, how)?;
        block.layout = *layout;
        Ok(block)
    }

    fn block_memory(
        &mut self,
        loc: Loc,
        mut memory: Box<Qualifier>,
        mut block: Box<InterfaceBlock>,
    ) -> Result<Box<InterfaceBlock>, Abort> {
        if !block.default_layout.has(Flags::BUFFER) {
            let message = "memory qualifiers can only be used in the declaration of shader \
                           storage blocks";
            self.state.error(loc, message);
        }
        self.merge(loc, &mut memory, &block.layout, Merge::Declarations)?;
        block.layout = *memory;
        Ok(block)
    }

    fn interface_block(
        &mut self,
        loc: Loc,
        mut block: Box<InterfaceBlock>,
    ) -> Result<Box<Node>, Abort> {
        if block.layout.has_layout() || block.layout.has_memory() {
            let layout = std::mem::take(&mut block.layout);
            self.merge(loc, &mut block.default_layout, &layout, Merge::Declarations)?;
        }
        block.layout = block.default_layout.clone();
        self.push_to_global(loc, &mut block.layout);
        Ok(Box::new(Node::Interface(block)))
    }
}

/// The declaration of members of a structure or a block.
fn members(loc: Loc, ty: Box<FullType>, declarations: Vec<Declaration>) -> Box<Node> {
    let mut list = declarators(loc, Some(ty));
    list.declarations = declarations;
    Box::new(Node::Declarators(*list))
}
