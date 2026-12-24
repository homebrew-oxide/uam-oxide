// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

// The preprocessor. The build script describes the format.

%token <Kind> DEFINED
%token ELIF_EXPANDED HASH_TOKEN DEFINE_TOKEN
%token <Text> FUNC_IDENTIFIER OBJ_IDENTIFIER
%token ELIF ELSE ENDIF
%token <Text> ERROR_TOKEN
%token IF IFDEF IFNDEF LINE
%token <Text> PRAGMA
%token UNDEF VERSION_TOKEN GARBAGE
%token <Text> IDENTIFIER
%token IF_EXPANDED
%token <Int> INTEGER
%token <Text> INTEGER_STRING
%token LINE_EXPANDED NEWLINE
%token <Text> OTHER
%token PLACEHOLDER
%token <Kind> SPACE PLUS_PLUS MINUS_MINUS PASTE OR AND '|' '^' '&' NOT_EQUAL EQUAL '<' '>'
%token <Kind> GREATER_OR_EQUAL LESS_OR_EQUAL RIGHT_SHIFT LEFT_SHIFT '+' '-' '*' '/' '%'
%token UNARY
%token <Kind> '(' ')' '!' '~' ',' '[' ']' '{' '}' '.' ';' '='

%type <Kind> operator
%type <Int> integer_constant version_constant
%type <Condition> expression
%type <Names> identifier_list
%type <Token> preprocessing_token
%type <List> pp_tokens replacement_list text_line

%left OR
%left AND
%left '|'
%left '^'
%left '&'
%left EQUAL NOT_EQUAL
%left '<' '>' LESS_OR_EQUAL GREATER_OR_EQUAL
%left LEFT_SHIFT RIGHT_SHIFT
%left '+' '-'
%left '*' '/' '%'
%right UNARY

// Nothing here makes a tree.
%flat input expression identifier_list pp_tokens

%%

input:
   | input line
   ;

line:
   control_line
   | SPACE control_line
   | text_line { p.print_expanded($1)? }
   | expanded_line
   ;

expanded_line:
   IF_EXPANDED expression NEWLINE { p.if_expanded(@1, $2) }
   | ELIF_EXPANDED expression NEWLINE { p.elif_expanded(@1, $2) }
   | LINE_EXPANDED integer_constant NEWLINE { p.set_line($2, None) }
   | LINE_EXPANDED integer_constant integer_constant NEWLINE { p.set_line($2, Some($3)) }
   ;

define:
   OBJ_IDENTIFIER replacement_list NEWLINE { p.define(@1, $1, None, $2) }
   | FUNC_IDENTIFIER '(' ')' replacement_list NEWLINE { p.define(@1, $1, Some(Vec::new()), $4) }
   | FUNC_IDENTIFIER '(' identifier_list ')' replacement_list NEWLINE { p.define(@1, $1, Some($3), $5) }
   ;

control_line:
   control_line_success { p.output.push(b'\n') }
   | control_line_error
   | HASH_TOKEN LINE pp_tokens NEWLINE { p.line($3)? }
   ;

control_line_success:
   HASH_TOKEN DEFINE_TOKEN define
   | HASH_TOKEN UNDEF IDENTIFIER NEWLINE { p.undef(@1, $3) }
   | HASH_TOKEN IF pp_tokens NEWLINE { p.if_tokens(@1, $3)? }
   | HASH_TOKEN IF NEWLINE { p.if_nothing(@1) }
   | HASH_TOKEN IFDEF IDENTIFIER junk NEWLINE { let on = p.is_defined($3); p.push_if(@1, on) }
   | HASH_TOKEN IFNDEF IDENTIFIER junk NEWLINE { let on = !p.is_defined($3); p.push_if(@3, on) }
   | HASH_TOKEN ELIF pp_tokens NEWLINE { p.elif_tokens(@1, $3)? }
   | HASH_TOKEN ELIF NEWLINE { p.elif_nothing(@1) }
   | HASH_TOKEN ELSE { p.lexer.directive = true } NEWLINE { p.else_line(@1) }
   | HASH_TOKEN ENDIF { p.endif(@1) } NEWLINE
   | HASH_TOKEN VERSION_TOKEN version_constant NEWLINE { p.version_line(@1, $3, None) }
   | HASH_TOKEN VERSION_TOKEN version_constant IDENTIFIER NEWLINE { p.version_line(@1, $3, Some($4)) }
   | HASH_TOKEN NEWLINE { p.implicit_version() }
   | HASH_TOKEN PRAGMA NEWLINE { p.pragma($2) }
   ;

control_line_error:
   HASH_TOKEN ERROR_TOKEN NEWLINE { p.error_line(@1, $2) }
   | HASH_TOKEN DEFINE_TOKEN NEWLINE { p.error(@1, "#define without macro name") }
   | HASH_TOKEN GARBAGE pp_tokens NEWLINE { p.error(@1, "Illegal non-directive after #") }
   ;

integer_constant:
   INTEGER_STRING { p.integer($1) }
   | INTEGER
   ;

version_constant:
   INTEGER_STRING { p.version_number(@1, $1) }
   ;

expression:
   integer_constant { Condition::from($1) }
   | IDENTIFIER { p.undefined($1) }
   | expression OR expression { $1.or($3) }
   | expression AND expression { $1.and($3) }
   | expression '|' expression { $1.with($3, |a, b| a | b) }
   | expression '^' expression { $1.with($3, |a, b| a ^ b) }
   | expression '&' expression { $1.with($3, |a, b| a & b) }
   | expression NOT_EQUAL expression { $1.with($3, |a, b| (a != b).into()) }
   | expression EQUAL expression { $1.with($3, |a, b| (a == b).into()) }
   | expression GREATER_OR_EQUAL expression { $1.with($3, |a, b| (a >= b).into()) }
   | expression LESS_OR_EQUAL expression { $1.with($3, |a, b| (a <= b).into()) }
   | expression '>' expression { $1.with($3, |a, b| (a > b).into()) }
   | expression '<' expression { $1.with($3, |a, b| (a < b).into()) }
   | expression RIGHT_SHIFT expression { $1.with($3, |a, b| a.wrapping_shr(b as u32)) }
   | expression LEFT_SHIFT expression { $1.with($3, |a, b| a.wrapping_shl(b as u32)) }
   | expression '-' expression { $1.with($3, i64::wrapping_sub) }
   | expression '+' expression { $1.with($3, i64::wrapping_add) }
   | expression '%' expression { p.modulus(@1, $1, $3) }
   | expression '/' expression { p.quotient(@1, $1, $3) }
   | expression '*' expression { $1.with($3, i64::wrapping_mul) }
   | '!' expression %prec UNARY { $2.map(|a| (a == 0).into()) }
   | '~' expression %prec UNARY { $2.map(|a| !a) }
   | '-' expression %prec UNARY { $2.map(i64::wrapping_neg) }
   | '+' expression %prec UNARY { $2 }
   | '(' expression ')' { $2 }
   ;

identifier_list:
   IDENTIFIER { vec![$1] }
   | identifier_list ',' IDENTIFIER { let mut names = $1; names.push($3); names }
   ;

text_line:
   NEWLINE { None }
   | pp_tokens NEWLINE
   ;

replacement_list:
   { None }
   | pp_tokens
   ;

junk:
   | pp_tokens { p.error(@1, "extra tokens at end of directive") }
   ;

pp_tokens:
   preprocessing_token { p.first_token($1)? }
   | pp_tokens preprocessing_token { p.append_token($1, $2)? }
   ;

preprocessing_token:
   IDENTIFIER { p.text_token(token::IDENTIFIER, $1) }
   | INTEGER_STRING { p.text_token(token::INTEGER_STRING, $1) }
   | operator { p.plain_token($1) }
   | DEFINED { p.plain_token($1) }
   | OTHER { p.text_token(token::OTHER, $1) }
   | SPACE { p.plain_token($1) }
   ;

operator:
   '['
   | ']'
   | '('
   | ')'
   | '{'
   | '}'
   | '.'
   | '&'
   | '*'
   | '+'
   | '-'
   | '~'
   | '!'
   | '/'
   | '%'
   | LEFT_SHIFT
   | RIGHT_SHIFT
   | '<'
   | '>'
   | LESS_OR_EQUAL
   | GREATER_OR_EQUAL
   | EQUAL
   | NOT_EQUAL
   | '^'
   | '|'
   | AND
   | OR
   | ';'
   | ','
   | '='
   | PASTE
   | PLUS_PLUS
   | MINUS_MINUS
   ;
