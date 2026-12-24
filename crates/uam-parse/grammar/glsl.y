// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

// The language itself. The build script describes the format.

%token ATTRIBUTE CONST_TOK
%token <Type> BASIC_TYPE_TOK
%token BREAK BUFFER CONTINUE DO ELSE FOR IF DISCARD RETURN SWITCH CASE DEFAULT
%token CENTROID IN_TOK OUT_TOK INOUT_TOK UNIFORM VARYING SAMPLE
%token NOPERSPECTIVE FLAT SMOOTH
%token IMAGE1DSHADOW IMAGE2DSHADOW IMAGE1DARRAYSHADOW IMAGE2DARRAYSHADOW
%token COHERENT VOLATILE RESTRICT READONLY WRITEONLY
%token SHARED
%token STRUCT VOID_TOK WHILE
%token <Name> IDENTIFIER TYPE_IDENTIFIER NEW_IDENTIFIER
%token <Constant> FLOATCONSTANT DOUBLECONSTANT
%token <Int> INTCONSTANT
%token <Constant> UINTCONSTANT BOOLCONSTANT INT64CONSTANT UINT64CONSTANT
%token <Name> FIELD_SELECTION
%token LEFT_OP RIGHT_OP
%token INC_OP DEC_OP LE_OP GE_OP EQ_OP NE_OP
%token AND_OP OR_OP XOR_OP MUL_ASSIGN DIV_ASSIGN ADD_ASSIGN
%token MOD_ASSIGN LEFT_ASSIGN RIGHT_ASSIGN AND_ASSIGN XOR_ASSIGN OR_ASSIGN
%token SUB_ASSIGN
%token INVARIANT PRECISE
%token LOWP MEDIUMP HIGHP SUPERP PRECISION
%token VERSION_TOK EXTENSION LINE COLON EOL INTERFACE OUTPUT
%token PRAGMA_DEBUG_ON PRAGMA_DEBUG_OFF
%token PRAGMA_OPTIMIZE_ON PRAGMA_OPTIMIZE_OFF
%token PRAGMA_WARNING_ON PRAGMA_WARNING_OFF
%token PRAGMA_INVARIANT_ALL
%token LAYOUT_TOK
%token DOT_TOK
%token ASM CLASS UNION ENUM TYPEDEF TEMPLATE THIS PACKED_TOK GOTO
%token INLINE_TOK NOINLINE PUBLIC_TOK STATIC EXTERN EXTERNAL
%token LONG_TOK SHORT_TOK HALF FIXED_TOK UNSIGNED INPUT_TOK
%token HVEC2 HVEC3 HVEC4 FVEC2 FVEC3 FVEC4
%token SAMPLER3DRECT
%token SIZEOF CAST NAMESPACE USING
%token RESOURCE PATCH
%token SUBROUTINE
%token ERROR_TOK
%token COMMON PARTITION ACTIVE FILTER ROW_MAJOR
%token THEN
%token '(' ')' '[' ']' ',' '+' '-' '!' '~' '*' '/' '%' '<' '>' '&' '^' '|' '?' ':' '=' ';' '{' '}'

%type <Name> any_identifier variable_identifier
%type <Expr> primary_expression postfix_expression integer_expression function_call
%type <Expr> function_call_or_method function_call_generic function_call_header_no_parameters
%type <Expr> function_call_header_with_parameters function_call_header function_identifier
%type <Expr> unary_expression multiplicative_expression additive_expression shift_expression
%type <Expr> relational_expression equality_expression and_expression exclusive_or_expression
%type <Expr> inclusive_or_expression logical_and_expression logical_xor_expression
%type <Expr> logical_or_expression conditional_expression assignment_expression expression
%type <Expr> constant_expression initializer initializer_list
%type <Op> unary_operator assignment_operator
%type <Precision> precision_qualifier
%type <Qualifier> type_qualifier auxiliary_storage_qualifier storage_qualifier
%type <Qualifier> interpolation_qualifier layout_qualifier layout_qualifier_id_list
%type <Qualifier> layout_qualifier_id interface_block_layout_qualifier memory_qualifier
%type <Qualifier> subroutine_qualifier interface_qualifier parameter_qualifier
%type <Qualifier> parameter_direction_qualifier layout_uniform_defaults layout_buffer_defaults
%type <Qualifier> layout_in_defaults layout_out_defaults
%type <Subroutines> subroutine_type_list
%type <Type> basic_type_specifier_nonarray
%type <Specifier> type_specifier type_specifier_nonarray parameter_type_specifier
%type <Array> array_specifier
%type <FullType> fully_specified_type
%type <Struct> struct_specifier
%type <Function> function_prototype function_header function_header_with_parameters
%type <Function> function_declarator
%type <Parameter> parameter_declarator parameter_declaration
%type <Declarators> init_declarator_list single_declaration
%type <Declaration> struct_declarator
%type <Declarations> struct_declarator_list
%type <Node> struct_declaration member_declaration
%type <Nodes> struct_declaration_list member_list statement_list
%type <Compound> compound_statement compound_statement_no_new_scope
%type <Node> declaration declaration_statement statement simple_statement statement_no_new_scope
%type <Node> expression_statement selection_statement switch_statement iteration_statement
%type <Node> jump_statement condition for_init_statement function_definition
%type <Branches> selection_rest_statement
%type <Test> for_rest_statement
%type <Option> conditionopt external_declaration pragma_statement layout_defaults
%type <SwitchBody> switch_body
%type <CaseLabel> case_label
%type <CaseLabels> case_label_list
%type <Case> case_statement
%type <Cases> case_statement_list
%type <Block> interface_block basic_interface_block
%type <Instance> instance_name_opt

%right THEN ELSE

// These get longer, not deeper.
%flat initializer_list expression function_call_header_with_parameters
%flat function_header_with_parameters init_declarator_list struct_declarator_list
%flat struct_declaration_list member_list statement_list case_label_list case_statement
%flat case_statement_list subroutine_type_list array_specifier
%flat type_qualifier parameter_qualifier layout_qualifier_id_list interface_qualifier
%flat interface_block layout_uniform_defaults layout_buffer_defaults layout_in_defaults
%flat layout_out_defaults extension_statement_list external_declaration_list

%%

translation_unit:
   version_statement extension_statement_list { p.symbols.add_builtin_types(&p.state) }
   external_declaration_list
   ;

version_statement:
   | VERSION_TOK INTCONSTANT EOL { p.version(@2, $2, None)? }
   | VERSION_TOK INTCONSTANT any_identifier EOL { p.version(@2, $2, Some($3))? }
   ;

pragma_statement:
   PRAGMA_DEBUG_ON EOL { None }
   | PRAGMA_DEBUG_OFF EOL { None }
   | PRAGMA_OPTIMIZE_ON EOL { None }
   | PRAGMA_OPTIMIZE_OFF EOL { None }
   | PRAGMA_INVARIANT_ALL EOL { p.invariant_all(@1); None }
   | PRAGMA_WARNING_ON EOL { Some(Box::new(Node::Warnings(Loc::default(), true))) }
   | PRAGMA_WARNING_OFF EOL { Some(Box::new(Node::Warnings(Loc::default(), false))) }
   ;

extension_statement_list:
   | extension_statement_list extension_statement
   ;

any_identifier:
   IDENTIFIER
   | TYPE_IDENTIFIER
   | NEW_IDENTIFIER
   ;

extension_statement:
   EXTENSION any_identifier COLON any_identifier EOL { p.extension(($2, @2), ($4, @4))? }
   ;

external_declaration_list:
   external_declaration { p.state.translation_unit.extend($1.map(|node| *node)) }
   | external_declaration_list external_declaration { p.state.translation_unit.extend($2.map(|node| *node)) }
   | external_declaration_list extension_statement { p.late_extension(@2)? }
   ;

variable_identifier:
   IDENTIFIER
   | NEW_IDENTIFIER
   ;

primary_expression:
   variable_identifier { Expr::new(@1, ExprKind::Identifier($1)) }
   | INTCONSTANT { Expr::new(@1, ExprKind::Int($1)) }
   | UINTCONSTANT { Expr::new(@1, $1) }
   | INT64CONSTANT { Expr::new(@1, $1) }
   | UINT64CONSTANT { Expr::new(@1, $1) }
   | FLOATCONSTANT { Expr::new(@1, $1) }
   | DOUBLECONSTANT { Expr::new(@1, $1) }
   | BOOLCONSTANT { Expr::new(@1, $1) }
   | '(' expression ')' { $2 }
   ;

postfix_expression:
   primary_expression
   | postfix_expression '[' integer_expression ']' { operation(@1, @4, Op::ArrayIndex, vec![$1, $3]) }
   | function_call
   | postfix_expression DOT_TOK FIELD_SELECTION { Expr::new(Loc::range(@1, @3), ExprKind::Field(Box::new($1), $3)) }
   | postfix_expression INC_OP { operation(@1, @2, Op::PostInc, vec![$1]) }
   | postfix_expression DEC_OP { operation(@1, @2, Op::PostDec, vec![$1]) }
   ;

integer_expression:
   expression
   ;

function_call:
   function_call_or_method
   ;

function_call_or_method:
   function_call_generic
   ;

function_call_generic:
   function_call_header_with_parameters ')'
   | function_call_header_no_parameters ')'
   ;

function_call_header_no_parameters:
   function_call_header VOID_TOK
   | function_call_header
   ;

function_call_header_with_parameters:
   function_call_header assignment_expression { argument(@1, $1, $2) }
   | function_call_header_with_parameters ',' assignment_expression { argument(@1, $1, $3) }
   ;

function_call_header:
   function_identifier '('
   ;

function_identifier:
   type_specifier { Expr::new(@1, ExprKind::Call(Callee::Type($1), Vec::new())) }
   | postfix_expression { Expr::new(@1, ExprKind::Call(Callee::Expr(Box::new($1)), Vec::new())) }
   ;

unary_expression:
   postfix_expression
   | INC_OP unary_expression { Expr::new(@1, ExprKind::Op(Op::PreInc, vec![$2])) }
   | DEC_OP unary_expression { Expr::new(@1, ExprKind::Op(Op::PreDec, vec![$2])) }
   | unary_operator unary_expression { operation(@1, @2, $1, vec![$2]) }
   ;

unary_operator:
   '+' { Op::Plus }
   | '-' { Op::Neg }
   | '!' { Op::LogicNot }
   | '~' { Op::BitNot }
   ;

multiplicative_expression:
   unary_expression
   | multiplicative_expression '*' unary_expression { operation(@1, @3, Op::Mul, vec![$1, $3]) }
   | multiplicative_expression '/' unary_expression { operation(@1, @3, Op::Div, vec![$1, $3]) }
   | multiplicative_expression '%' unary_expression { operation(@1, @3, Op::Mod, vec![$1, $3]) }
   ;

additive_expression:
   multiplicative_expression
   | additive_expression '+' multiplicative_expression { operation(@1, @3, Op::Add, vec![$1, $3]) }
   | additive_expression '-' multiplicative_expression { operation(@1, @3, Op::Sub, vec![$1, $3]) }
   ;

shift_expression:
   additive_expression
   | shift_expression LEFT_OP additive_expression { operation(@1, @3, Op::LeftShift, vec![$1, $3]) }
   | shift_expression RIGHT_OP additive_expression { operation(@1, @3, Op::RightShift, vec![$1, $3]) }
   ;

relational_expression:
   shift_expression
   | relational_expression '<' shift_expression { operation(@1, @3, Op::Less, vec![$1, $3]) }
   | relational_expression '>' shift_expression { operation(@1, @3, Op::Greater, vec![$1, $3]) }
   | relational_expression LE_OP shift_expression { operation(@1, @3, Op::LessEqual, vec![$1, $3]) }
   | relational_expression GE_OP shift_expression { operation(@1, @3, Op::GreaterEqual, vec![$1, $3]) }
   ;

equality_expression:
   relational_expression
   | equality_expression EQ_OP relational_expression { operation(@1, @3, Op::Equal, vec![$1, $3]) }
   | equality_expression NE_OP relational_expression { operation(@1, @3, Op::NotEqual, vec![$1, $3]) }
   ;

and_expression:
   equality_expression
   | and_expression '&' equality_expression { operation(@1, @3, Op::BitAnd, vec![$1, $3]) }
   ;

exclusive_or_expression:
   and_expression
   | exclusive_or_expression '^' and_expression { operation(@1, @3, Op::BitXor, vec![$1, $3]) }
   ;

inclusive_or_expression:
   exclusive_or_expression
   | inclusive_or_expression '|' exclusive_or_expression { operation(@1, @3, Op::BitOr, vec![$1, $3]) }
   ;

logical_and_expression:
   inclusive_or_expression
   | logical_and_expression AND_OP inclusive_or_expression { operation(@1, @3, Op::LogicAnd, vec![$1, $3]) }
   ;

logical_xor_expression:
   logical_and_expression
   | logical_xor_expression XOR_OP logical_and_expression { operation(@1, @3, Op::LogicXor, vec![$1, $3]) }
   ;

logical_or_expression:
   logical_xor_expression
   | logical_or_expression OR_OP logical_xor_expression { operation(@1, @3, Op::LogicOr, vec![$1, $3]) }
   ;

conditional_expression:
   logical_or_expression
   | logical_or_expression '?' expression ':' assignment_expression { operation(@1, @5, Op::Conditional, vec![$1, $3, $5]) }
   ;

assignment_expression:
   conditional_expression
   | unary_expression assignment_operator assignment_expression { operation(@1, @3, $2, vec![$1, $3]) }
   ;

assignment_operator:
   '=' { Op::Assign }
   | MUL_ASSIGN { Op::MulAssign }
   | DIV_ASSIGN { Op::DivAssign }
   | MOD_ASSIGN { Op::ModAssign }
   | ADD_ASSIGN { Op::AddAssign }
   | SUB_ASSIGN { Op::SubAssign }
   | LEFT_ASSIGN { Op::LeftShiftAssign }
   | RIGHT_ASSIGN { Op::RightShiftAssign }
   | AND_ASSIGN { Op::AndAssign }
   | XOR_ASSIGN { Op::XorAssign }
   | OR_ASSIGN { Op::OrAssign }
   ;

expression:
   assignment_expression
   | expression ',' assignment_expression { sequence(Loc::range(@1, @3), $1, $3) }
   ;

constant_expression:
   conditional_expression
   ;

declaration:
   function_prototype ';' { p.symbols.pop_scope(); Box::new(Node::Function(*$1)) }
   | init_declarator_list ';' { Box::new(Node::Declarators(*$1)) }
   | PRECISION precision_qualifier type_specifier ';' { Box::new(Node::TypeSpecifier(TypeSpecifier { default_precision: $2, ..*$3 })) }
   | interface_block { p.interface_block(@1, $1)? }
   ;

function_prototype:
   function_declarator ')'
   ;

function_declarator:
   function_header
   | function_header_with_parameters
   ;

function_header_with_parameters:
   function_header parameter_declaration { let mut function = $1; function.parameters.push(*$2); function }
   | function_header_with_parameters ',' parameter_declaration { let mut function = $1; function.parameters.push(*$3); function }
   ;

function_header:
   fully_specified_type variable_identifier '(' { p.function_header($1, $2, @2) }
   ;

parameter_declarator:
   type_specifier any_identifier { p.parameter(Loc::range(@1, @2), $1, @1, $2, None) }
   | layout_qualifier type_specifier any_identifier { p.parameter_layout(@1)? }
   | type_specifier any_identifier array_specifier { p.parameter(Loc::range(@1, @3), $1, @1, $2, Some($3)) }
   ;

parameter_declaration:
   parameter_qualifier parameter_declarator { p.qualified_parameter(@1, $1, $2) }
   | parameter_qualifier parameter_type_specifier { p.unnamed_parameter((@1, @2), $1, $2) }
   ;

parameter_qualifier:
   { Box::default() }
   | CONST_TOK parameter_qualifier { p.single_qualifier(@1, $2, Flags::CONSTANT, "duplicate const qualifier") }
   | PRECISE parameter_qualifier { p.single_qualifier(@1, $2, Flags::PRECISE, "duplicate precise qualifier") }
   | parameter_direction_qualifier parameter_qualifier { p.parameter_direction(@1, $1, $2) }
   | precision_qualifier parameter_qualifier { p.precision(@1, $1, $2) }
   | memory_qualifier parameter_qualifier { p.merged(@1, $1, $2) }
   ;

parameter_direction_qualifier:
   IN_TOK { flag(Flags::IN) }
   | OUT_TOK { flag(Flags::OUT) }
   | INOUT_TOK { flag(Flags::IN | Flags::OUT) }
   ;

parameter_type_specifier:
   type_specifier
   ;

init_declarator_list:
   single_declaration
   | init_declarator_list ',' any_identifier { p.add_declaration($1, @3, $3, None, None) }
   | init_declarator_list ',' any_identifier array_specifier { p.add_declaration($1, Loc::range(@3, @4), $3, Some($4), None) }
   | init_declarator_list ',' any_identifier array_specifier '=' initializer { p.add_declaration($1, Loc::range(@3, @4), $3, Some($4), Some($6)) }
   | init_declarator_list ',' any_identifier '=' initializer { p.add_declaration($1, @3, $3, None, Some($5)) }
   ;

single_declaration:
   fully_specified_type { declarators(@1, Some($1)) }
   | fully_specified_type any_identifier { p.add_declaration(declarators(Loc::range(@1, @2), Some($1)), @2, $2, None, None) }
   | fully_specified_type any_identifier array_specifier { p.add_declaration(declarators(Loc::range(@1, @3), Some($1)), Loc::range(@2, @3), $2, Some($3), None) }
   | fully_specified_type any_identifier array_specifier '=' initializer { p.add_declaration(declarators(Loc::range(@1, @3), Some($1)), Loc::range(@2, @3), $2, Some($3), Some($5)) }
   | fully_specified_type any_identifier '=' initializer { p.add_declaration(declarators(Loc::range(@1, @2), Some($1)), @2, $2, None, Some($4)) }
   | INVARIANT variable_identifier { redeclaration(@1, $2, @2, true) }
   | PRECISE variable_identifier { redeclaration(@1, $2, @2, false) }
   ;

fully_specified_type:
   type_specifier { full_type(@1, Box::default(), $1) }
   | type_qualifier type_specifier { p.qualified_type((@1, @2), $1, $2) }
   ;

layout_qualifier:
   LAYOUT_TOK '(' layout_qualifier_id_list ')' { $3 }
   ;

layout_qualifier_id_list:
   layout_qualifier_id
   | layout_qualifier_id_list ',' layout_qualifier_id { p.layout_list(@3, $1, $3)? }
   ;

layout_qualifier_id:
   any_identifier { p.layout_word(@1, $1)? }
   | any_identifier '=' constant_expression { p.layout_value(@1, $1, @3, $3)? }
   | interface_block_layout_qualifier
   ;

interface_block_layout_qualifier:
   ROW_MAJOR { flag(Flags::ROW_MAJOR) }
   | PACKED_TOK { flag(Flags::PACKED) }
   | SHARED { flag(Flags::SHARED) }
   ;

subroutine_qualifier:
   SUBROUTINE { flag(Flags::SUBROUTINE) }
   | SUBROUTINE '(' subroutine_type_list ')' { subroutines($3) }
   ;

subroutine_type_list:
   any_identifier { vec![declaration(@1, $1, None, None)] }
   | subroutine_type_list ',' any_identifier { let mut list = $1; list.push(declaration(@3, $3, None, None)); list }
   ;

interpolation_qualifier:
   SMOOTH { flag(Flags::SMOOTH) }
   | FLAT { flag(Flags::FLAT) }
   | NOPERSPECTIVE { flag(Flags::NOPERSPECTIVE) }
   ;

type_qualifier:
   INVARIANT { flag(Flags::INVARIANT) }
   | PRECISE { flag(Flags::PRECISE) }
   | auxiliary_storage_qualifier
   | storage_qualifier
   | interpolation_qualifier
   | layout_qualifier
   | memory_qualifier
   | subroutine_qualifier
   | precision_qualifier { Box::new(Qualifier { precision: $1, ..Qualifier::default() }) }
   | PRECISE type_qualifier { p.single_qualifier(@1, $2, Flags::PRECISE, "duplicate \"precise\" qualifier") }
   | INVARIANT type_qualifier { p.invariant(@1, $2) }
   | interpolation_qualifier type_qualifier { p.interpolation(@1, $1, $2) }
   | layout_qualifier type_qualifier { p.layout(@1, $1, $2) }
   | subroutine_qualifier type_qualifier { p.merged(@1, $1, $2) }
   | auxiliary_storage_qualifier type_qualifier { p.auxiliary_storage(@1, $1, $2) }
   | storage_qualifier type_qualifier { p.storage(@1, $1, $2) }
   | precision_qualifier type_qualifier { p.precision(@1, $1, $2) }
   | memory_qualifier type_qualifier { p.merged(@1, $1, $2) }
   ;

auxiliary_storage_qualifier:
   CENTROID { flag(Flags::CENTROID) }
   | SAMPLE { flag(Flags::SAMPLE) }
   | PATCH { flag(Flags::PATCH) }
   ;

storage_qualifier:
   CONST_TOK { flag(Flags::CONSTANT) }
   | ATTRIBUTE { flag(Flags::ATTRIBUTE) }
   | VARYING { flag(Flags::VARYING) }
   | IN_TOK { flag(Flags::IN) }
   | OUT_TOK { p.out() }
   | INOUT_TOK { p.inout(@1) }
   | UNIFORM { flag(Flags::UNIFORM) }
   | BUFFER { flag(Flags::BUFFER) }
   | SHARED { flag(Flags::SHARED_STORAGE) }
   ;

memory_qualifier:
   COHERENT { flag(Flags::COHERENT) }
   | VOLATILE { flag(Flags::VOLATILE) }
   | RESTRICT { flag(Flags::RESTRICT) }
   | READONLY { flag(Flags::READ_ONLY) }
   | WRITEONLY { flag(Flags::WRITE_ONLY) }
   ;

array_specifier:
   '[' ']' { array(@1, @2, unsized_dimension()) }
   | '[' constant_expression ']' { array(@1, @3, $2) }
   | array_specifier '[' ']' { p.add_dimension(@1, $1, unsized_dimension()) }
   | array_specifier '[' constant_expression ']' { p.add_dimension(@1, $1, $3) }
   ;

type_specifier:
   type_specifier_nonarray
   | type_specifier_nonarray array_specifier { Box::new(TypeSpecifier { array: Some(Rc::new($2)), ..*$1 }) }
   ;

type_specifier_nonarray:
   basic_type_specifier_nonarray { specifier(@1, $1.name(), Some($1), None) }
   | struct_specifier { specifier(@1, $1.name.unwrap_or_default(), None, Some($1)) }
   | TYPE_IDENTIFIER { specifier(@1, $1, None, None) }
   ;

basic_type_specifier_nonarray:
   VOID_TOK { Type::VOID }
   | BASIC_TYPE_TOK
   ;

precision_qualifier:
   HIGHP { p.state.check_precision_qualifiers_allowed(@1); Precision::High }
   | MEDIUMP { p.state.check_precision_qualifiers_allowed(@1); Precision::Medium }
   | LOWP { p.state.check_precision_qualifiers_allowed(@1); Precision::Low }
   ;

struct_specifier:
   STRUCT any_identifier '{' struct_declaration_list '}' { p.symbols.add_type($2, Type::VOID); structure(Loc::range(@2, @5), $2, $4) }
   | STRUCT '{' struct_declaration_list '}' { structure(Loc::range(@2, @4), "#anon_struct", $3) }
   ;

struct_declaration_list:
   struct_declaration { vec![*$1] }
   | struct_declaration_list struct_declaration { let mut list = $1; list.push(*$2); list }
   ;

struct_declaration:
   fully_specified_type struct_declarator_list ';' { p.struct_declaration((@1, @2), $1, $2) }
   ;

struct_declarator_list:
   struct_declarator { vec![$1] }
   | struct_declarator_list ',' struct_declarator { let mut list = $1; list.push($3); list }
   ;

struct_declarator:
   any_identifier { declaration(@1, $1, None, None) }
   | any_identifier array_specifier { declaration(Loc::range(@1, @2), $1, Some($2), None) }
   ;

initializer:
   assignment_expression
   | '{' initializer_list '}' { $2 }
   | '{' initializer_list ',' '}' { $2 }
   ;

initializer_list:
   initializer { Expr::new(@1, ExprKind::Aggregate { items: vec![$1], constructor_type: Cell::new(None) }) }
   | initializer_list ',' initializer { add_item($1, $3) }
   ;

declaration_statement:
   declaration
   ;

statement:
   compound_statement { Box::new(Node::Compound($1)) }
   | simple_statement
   ;

simple_statement:
   declaration_statement
   | expression_statement
   | selection_statement
   | switch_statement
   | iteration_statement
   | jump_statement
   ;

compound_statement:
   '{' '}' { compound(Loc::range(@1, @2), true, Vec::new()) }
   | '{' { p.symbols.push_scope() } statement_list '}' { p.symbols.pop_scope(); compound(Loc::range(@1, @4), true, $3) }
   ;

statement_no_new_scope:
   compound_statement_no_new_scope { Box::new(Node::Compound($1)) }
   | simple_statement
   ;

compound_statement_no_new_scope:
   '{' '}' { compound(Loc::range(@1, @2), false, Vec::new()) }
   | '{' statement_list '}' { compound(Loc::range(@1, @3), false, $2) }
   ;

statement_list:
   statement { vec![*$1] }
   | statement_list statement { let mut list = $1; list.push(*$2); list }
   ;

expression_statement:
   ';' { Box::new(Node::ExprStatement(@1, None)) }
   | expression ';' { Box::new(Node::ExprStatement(@1, Some($1))) }
   ;

selection_statement:
   IF '(' expression ')' selection_rest_statement { let (then, other) = $5; Box::new(Node::If(Loc::range(@1, @5), $3, Some(then), other)) }
   ;

selection_rest_statement:
   statement ELSE statement { ($1, Some($3)) }
   | statement %prec THEN { ($1, None) }
   ;

condition:
   expression { Box::new(Node::Expr($1)) }
   | fully_specified_type any_identifier '=' initializer { condition(@1, $1, declaration(Loc::range(@2, @4), $2, None, Some($4))) }
   ;

switch_statement:
   SWITCH '(' expression ')' switch_body { switch(Loc::range(@1, @5), $3, $5) }
   ;

switch_body:
   '{' '}' { (Loc::range(@1, @2), None) }
   | '{' case_statement_list '}' { (Loc::range(@1, @3), Some($2)) }
   ;

case_label:
   CASE expression ':' { CaseLabel { loc: @2, value: Some($2) } }
   | DEFAULT ':' { CaseLabel { loc: @2, value: None } }
   ;

case_label_list:
   case_label { (@1, vec![$1]) }
   | case_label_list case_label { let (loc, mut labels) = $1; labels.push($2); (loc, labels) }
   ;

case_statement:
   case_label_list statement { let (labels_loc, labels) = $1; Case { loc: @2, labels_loc, labels, statements: vec![*$2] } }
   | case_statement statement { let mut case = $1; case.statements.push(*$2); case }
   ;

case_statement_list:
   case_statement { Cases { loc: @1, cases: vec![$1] } }
   | case_statement_list case_statement { let mut list = $1; list.cases.push($2); list }
   ;

iteration_statement:
   WHILE '(' condition ')' statement_no_new_scope { iteration(Loc::range(@1, @4), LoopMode::While, None, (Some($3), None), $5) }
   | DO statement WHILE '(' expression ')' ';' { iteration(Loc::range(@1, @6), LoopMode::DoWhile, None, (Some(Box::new(Node::Expr($5))), None), $2) }
   | FOR '(' for_init_statement for_rest_statement ')' statement_no_new_scope { iteration(Loc::range(@1, @6), LoopMode::For, Some($3), $4, $6) }
   ;

for_init_statement:
   expression_statement
   | declaration_statement
   ;

conditionopt:
   condition { Some($1) }
   | { None }
   ;

for_rest_statement:
   conditionopt ';' { ($1, None) }
   | conditionopt ';' expression { ($1, Some($3)) }
   ;

jump_statement:
   CONTINUE ';' { Box::new(Node::Jump(@1, JumpMode::Continue, None)) }
   | BREAK ';' { Box::new(Node::Jump(@1, JumpMode::Break, None)) }
   | RETURN ';' { Box::new(Node::Jump(@1, JumpMode::Return, None)) }
   | RETURN expression ';' { Box::new(Node::Jump(Loc::range(@1, @2), JumpMode::Return, Some($2))) }
   | DISCARD ';' { Box::new(Node::Jump(@1, JumpMode::Discard, None)) }
   ;

external_declaration:
   function_definition { Some($1) }
   | declaration { Some($1) }
   | pragma_statement
   | layout_defaults
   | ';' { None }
   ;

function_definition:
   function_prototype compound_statement_no_new_scope { p.symbols.pop_scope(); Box::new(Node::Definition(Loc::range(@1, @2), *$1, $2)) }
   ;

interface_block:
   basic_interface_block
   | layout_qualifier interface_block { p.block_layout(@1, $1, $2)? }
   | memory_qualifier interface_block { p.block_memory(@1, $1, $2)? }
   ;

basic_interface_block:
   interface_qualifier NEW_IDENTIFIER '{' member_list '}' instance_name_opt ';' { p.basic_block(@1, *$1, $2, $4, $6) }
   ;

interface_qualifier:
   IN_TOK { flag(Flags::IN) }
   | OUT_TOK { flag(Flags::OUT) }
   | UNIFORM { flag(Flags::UNIFORM) }
   | BUFFER { flag(Flags::BUFFER) }
   | auxiliary_storage_qualifier interface_qualifier { p.patch_block(@1, $1, $2) }
   ;

instance_name_opt:
   { None }
   | NEW_IDENTIFIER { Some((@1, $1, None)) }
   | NEW_IDENTIFIER array_specifier { Some((Loc::range(@1, @2), $1, Some($2))) }
   ;

// The members are in reverse order until the block is complete.
member_list:
   member_declaration { vec![*$1] }
   | member_declaration member_list { let mut list = $2; list.push(*$1); list }
   ;

member_declaration:
   fully_specified_type struct_declarator_list ';' { p.member_declaration((@1, @2), $1, $2) }
   ;

layout_uniform_defaults:
   layout_qualifier layout_uniform_defaults { p.layout_defaults(@1, $1, $2)? }
   | layout_qualifier UNIFORM ';'
   ;

layout_buffer_defaults:
   layout_qualifier layout_buffer_defaults { p.layout_defaults(@1, $1, $2)? }
   | layout_qualifier BUFFER ';'
   ;

layout_in_defaults:
   layout_qualifier layout_in_defaults { let q = p.layout_defaults(@1, $1, $2)?; p.check_in(@1, q)? }
   | layout_qualifier IN_TOK ';' { p.check_in(@1, $1)? }
   ;

layout_out_defaults:
   layout_qualifier layout_out_defaults { let q = p.layout_defaults(@1, $1, $2)?; p.check_out(@1, q)? }
   | layout_qualifier OUT_TOK ';' { p.check_out(@1, $1)? }
   ;

layout_defaults:
   layout_uniform_defaults { p.default_uniform(@1, $1)?; None }
   | layout_buffer_defaults { p.default_buffer(@1, $1)?; None }
   | layout_in_defaults { p.default_in(@1, $1)? }
   | layout_out_defaults { p.default_out(@1, $1)? }
   ;
