// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

//! The preprocessor. It expands macros and drops the lines that conditionals turn off. Lines with
//! `#version`, `#extension`, `#pragma` and `#line` stay for the parser behind it.

mod expand;
mod lexer;
mod tokens;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{Display, Write as _};
use std::io::Write as _;
use std::vec::IntoIter;

use uam_ast::Loc;

use self::Preprocessor as Actions;
use self::expand::Active;
use self::lexer::{Lexer, newline};
use self::tokens::{Arena, Data, List, Text, Token, TooLarge};
use crate::directive;
use crate::lr::{self, Abort, Rule, Tables};

include!(concat!(env!("OUT_DIR"), "/glcpp.rs"));

/// The value of a condition.
#[derive(Clone, Copy, Debug)]
pub struct Condition {
    value: i64,
    /// OpenGL ES does not allow names without a macro in conditions.
    undefined: Option<Text>,
}

impl From<i64> for Condition {
    fn from(value: i64) -> Self {
        Self {
            value,
            undefined: None,
        }
    }
}

impl Condition {
    fn map(self, f: impl Fn(i64) -> i64) -> Self {
        Self {
            value: f(self.value),
            ..self
        }
    }

    fn with(self, other: Self, f: impl Fn(i64, i64) -> i64) -> Self {
        Self {
            value: f(self.value, other.value),
            undefined: self.undefined.or(other.undefined),
        }
    }

    /// Joins two conditions. The second one only counts if the first one does not decide.
    fn or(self, other: Self) -> Self {
        let other_undefined = other.undefined.filter(|_| self.value == 0);
        Self {
            value: (self.value != 0 || other.value != 0).into(),
            undefined: self.undefined.or(other_undefined),
        }
    }

    fn and(self, other: Self) -> Self {
        let other_undefined = other.undefined.filter(|_| self.value != 0);
        Self {
            value: (self.value != 0 && other.value != 0).into(),
            undefined: self.undefined.or(other_undefined),
        }
    }
}

#[derive(Debug)]
pub enum Value {
    None,
    /// The number of a token.
    Kind(u16),
    Int(i64),
    Text(Text),
    Condition(Condition),
    Names(Vec<Text>),
    Token(Token),
    List(Option<List>),
}

fn take(values: &mut Vec<Value>) -> Value {
    values.pop().unwrap_or(Value::None)
}

#[derive(Debug)]
struct Macro {
    /// `None` for a macro without parentheses.
    parameters: Option<Vec<Text>>,
    replacements: Option<List>,
}

/// Which lines are dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    No,
    ToElse,
    ToEndif,
}

/// An open `#if`.
#[derive(Debug)]
struct Conditional {
    loc: Loc,
    kind: Skip,
    has_else: bool,
}

/// Whether `defined` in an expanded line is replaced by 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Defined {
    Keep,
    Evaluate,
}

#[doc(alias = "glcpp_parser")]
#[derive(Debug)]
pub struct Preprocessor {
    arena: Arena,
    /// Text of pasted tokens stands behind the source.
    source_len: usize,
    lexer: Lexer,
    /// The rest of a line with `#if`, `#elif` or `#line` behind the expansion of its macros.
    expanded: Option<IntoIter<Token>>,
    defines: HashMap<Box<[u8]>, Macro>,
    /// The macros that are being expanded.
    active: Vec<Active>,
    active_count: u32,
    /// How many calls of macros are around the current one.
    nesting: usize,
    skips: Vec<Conditional>,
    version: u32,
    version_set: bool,
    is_gles: bool,
    output: Vec<u8>,
    messages: String,
    failed: bool,
}

/// What the preprocessor makes of a shader.
#[derive(Debug)]
pub struct Preprocessed {
    pub text: Vec<u8>,
    pub messages: String,
    /// There was an error, so the text is of no use.
    pub failed: bool,
}

/// Runs the preprocessor. The source ends with its first NUL.
#[doc(alias = "glcpp_preprocess")]
pub fn preprocess(source: &[u8]) -> Preprocessed {
    let source = source.split(|c| *c == 0).next().unwrap_or_default();
    let source = remove_line_continuations(source).into_owned();
    let mut preprocessor = Preprocessor {
        source_len: source.len(),
        arena: Arena::new(source),
        lexer: Lexer::new(),
        expanded: None,
        defines: HashMap::new(),
        active: Vec::new(),
        active_count: 0,
        nesting: 0,
        skips: Vec::new(),
        version: 0,
        version_set: false,
        is_gles: false,
        output: Vec::new(),
        messages: String::new(),
        failed: false,
    };
    // The error is in the messages.
    let _ = lr::parse(&mut preprocessor);
    if let Some(open) = preprocessor.skips.last() {
        preprocessor.error(open.loc, "Unterminated #if\n");
    }
    Preprocessed {
        text: preprocessor.output,
        messages: preprocessor.messages,
        failed: preprocessor.failed,
    }
}

/// Joins lines that end with a backslash. The lines behind them keep their numbers, because the
/// missing newlines are added at the end of the joined line.
fn remove_line_continuations(source: &[u8]) -> Cow<'_, [u8]> {
    let find = |from: usize, c: u8| Some(from + source[from..].iter().position(|b| *b == c)?);
    let Some(first) = find(0, b'\\') else {
        return source.into();
    };
    let separator: &[u8] = match (find(0, b'\r'), find(0, b'\n')) {
        (Some(_), None) => b"\r",
        (Some(cr), Some(lf)) if lf == cr + 1 => b"\r\n",
        (Some(cr), Some(lf)) if cr == lf + 1 => b"\n\r",
        _ => b"\n",
    };

    let mut out = Vec::with_capacity(source.len());
    let mut backslash = Some(first);
    // Everything in front of `copied` is in the output.
    let mut copied = 0;
    let mut search = 0;
    let mut missing = 0;
    loop {
        if missing > 0 {
            let rest = &source[search..];
            let line = rest.iter().position(|c| matches!(c, b'\r' | b'\n'));
            if let Some(end) = line.map(|line| search + line)
                && backslash.is_none_or(|backslash| end < backslash)
            {
                out.extend_from_slice(&source[copied..=end]);
                out.extend_from_slice(&separator.repeat(missing));
                missing = 0;
                copied = end + newline(&source[end..]);
            }
        }
        let Some(at) = backslash else {
            break;
        };
        search = at + 1;
        let newline = newline(&source[search..]);
        if newline > 0 {
            missing += 1;
            out.extend_from_slice(&source[copied..at]);
            copied = search + newline;
            search = copied;
        }
        backslash = find(search, b'\\');
    }
    out.extend_from_slice(&source[copied..]);
    out.into()
}

impl lr::Parser for Preprocessor {
    type Value = Value;
    const TABLES: &'static Tables = &TABLES;

    fn next_token(&mut self) -> (u16, Value) {
        let token = self.next();
        (token.kind, token.into())
    }

    fn loc(&self) -> Loc {
        self.lexer.loc
    }

    fn reduce(&mut self, rule: u16, values: &mut Vec<Value>, locs: &[Loc]) -> Result<Value, Abort> {
        reduce(self, rule, values, locs)
    }

    fn syntax_error(&mut self, message: &str) {
        self.error(self.lexer.loc, message);
    }
}

impl Preprocessor {
    #[doc(alias = "glcpp_error")]
    fn error(&mut self, loc: Loc, message: impl Display) {
        self.failed = true;
        self.message(loc, "error", message);
    }

    #[doc(alias = "glcpp_warning")]
    fn warning(&mut self, loc: Loc, message: impl Display) {
        self.message(loc, "warning", message);
    }

    fn message(&mut self, loc: Loc, kind: &str, message: impl Display) {
        // Writing to a string does not fail.
        let _ = writeln!(
            self.messages,
            "{}:{}({}): preprocessor {kind}: {message}",
            loc.source, loc.first_line, loc.first_column
        );
    }

    fn too_large(&mut self, _: TooLarge) -> Abort {
        self.error(self.lexer.loc, "the macros make the shader too large");
        Abort
    }

    fn text_token(&self, kind: u16, text: Text) -> Token {
        Token {
            kind,
            data: Data::Text(text),
            loc: self.lexer.loc,
        }
    }

    fn plain_token(&self, kind: u16) -> Token {
        Token {
            loc: self.lexer.loc,
            ..Token::plain(kind)
        }
    }

    fn first_token(&mut self, token: Token) -> Result<Option<List>, Abort> {
        self.lexer.space_tokens = true;
        let list = self.arena.list_of(token);
        list.map(Some).map_err(|e| self.too_large(e))
    }

    fn append_token(&mut self, list: Option<List>, token: Token) -> Result<Option<List>, Abort> {
        let mut list = list.unwrap_or_default();
        let appended = self.arena.append(&mut list, token);
        appended.map_err(|e| self.too_large(e))?;
        Ok(Some(list))
    }

    /// The value of an integer in the base that its text says. It stops at the largest number.
    fn integer(&self, text: Text) -> i64 {
        let digits = self.arena[text].to_ascii_lowercase();
        let (base, digits) = match digits.as_slice() {
            [b'0', b'x', hex @ ..] => (16, hex),
            [b'0', octal @ ..] => (8, octal),
            decimal => (10, decimal),
        };
        parse_integer(digits, base)
    }

    /// The number of `#version`, which has to be decimal.
    fn version_number(&mut self, loc: Loc, text: Text) -> i64 {
        let digits = &self.arena[text];
        if digits.len() > 1 && digits[0] == b'0' {
            let text = self.arena.show(text);
            self.error(
                loc,
                format_args!("invalid #version \"{text}\" (not a decimal constant)"),
            );
            return 0;
        }
        parse_integer(digits, 10)
    }

    /// The value of a name without a macro.
    fn undefined(&self, name: Text) -> Condition {
        Condition {
            value: 0,
            undefined: self.is_gles.then_some(name),
        }
    }

    fn quotient(&mut self, loc: Loc, a: Condition, b: Condition) -> Condition {
        if b.value == 0 {
            self.error(loc, "division by 0 in preprocessor directive");
        }
        a.with(b, |a, b| if b == 0 { a } else { a.wrapping_div(b) })
    }

    fn modulus(&mut self, loc: Loc, a: Condition, b: Condition) -> Condition {
        if b.value == 0 {
            self.error(loc, "zero modulus in preprocessor directive");
        }
        a.with(b, |a, b| if b == 0 { a } else { a.wrapping_rem(b) })
    }

    fn check_condition(&mut self, loc: Loc, condition: Condition) -> bool {
        if let Some(name) = condition.undefined {
            let name = self.arena.show(name);
            self.error(
                loc,
                format_args!("undefined macro {name} in expression (illegal in GLES)"),
            );
        }
        // The original keeps the low 32 bits only.
        condition.value as i32 != 0
    }

    fn if_expanded(&mut self, loc: Loc, condition: Condition) {
        let on = self.check_condition(loc, condition);
        self.push_if(loc, on);
    }

    fn elif_expanded(&mut self, loc: Loc, condition: Condition) {
        let on = self.check_condition(loc, condition);
        self.change_if(loc, "elif", on);
    }

    fn set_line(&mut self, line: i64, source: Option<i64>) {
        self.lexer.new_line = Some(line as i32);
        let _ = write!(self.output, "#line {line}");
        if let Some(source) = source {
            self.lexer.new_source = Some(source as i32);
            let _ = write!(self.output, " {source}");
        }
        self.output.push(b'\n');
    }

    fn is_defined(&self, name: Text) -> bool {
        self.defines.contains_key(&self.arena[name])
    }

    /// What the innermost open `#if` does with the lines behind it.
    fn skip(&self) -> Skip {
        self.skips.last().map_or(Skip::No, |skip| skip.kind)
    }

    #[doc(alias = "_glcpp_parser_skip_stack_push_if")]
    fn push_if(&mut self, loc: Loc, condition: bool) {
        let kind = match self.skip() {
            Skip::No if condition => Skip::No,
            Skip::No => Skip::ToElse,
            _ => Skip::ToEndif,
        };
        self.skips.push(Conditional {
            loc,
            kind,
            has_else: false,
        });
    }

    #[doc(alias = "_glcpp_parser_skip_stack_change_if")]
    fn change_if(&mut self, loc: Loc, directive: &str, condition: bool) {
        match self.skips.last_mut() {
            None => self.error(loc, format_args!("#{directive} without #if\n")),
            Some(open) if open.kind != Skip::ToElse => open.kind = Skip::ToEndif,
            Some(open) if condition => open.kind = Skip::No,
            Some(_) => {}
        }
    }

    /// `#if` with a condition. In skipped lines nobody looks at the condition.
    fn if_tokens(&mut self, loc: Loc, condition: Option<List>) -> Result<(), Abort> {
        if self.skip() == Skip::No {
            return self.expand_and_read(token::IF_EXPANDED, condition, Defined::Evaluate);
        }
        self.push_if(loc, false);
        Ok(())
    }

    fn if_nothing(&mut self, loc: Loc) {
        if self.skip() == Skip::No {
            self.error(loc, "#if with no expression");
        }
        self.push_if(loc, false);
    }

    fn has_else(&self) -> bool {
        self.skips.last().is_some_and(|open| open.has_else)
    }

    fn elif_tokens(&mut self, loc: Loc, condition: Option<List>) -> Result<(), Abort> {
        if self.skip() == Skip::ToElse {
            return self.expand_and_read(token::ELIF_EXPANDED, condition, Defined::Evaluate);
        }
        if self.has_else() {
            self.error(loc, "#elif after #else");
        } else {
            self.change_if(loc, "elif", false);
        }
        Ok(())
    }

    fn elif_nothing(&mut self, loc: Loc) {
        if self.skip() == Skip::ToElse {
            self.error(loc, "#elif with no expression");
        } else if self.has_else() {
            self.error(loc, "#elif after #else");
        } else {
            self.change_if(loc, "elif", false);
            self.warning(loc, "ignoring illegal #elif without expression");
        }
    }

    fn else_line(&mut self, loc: Loc) {
        if self.has_else() {
            self.error(loc, "multiple #else");
            return;
        }
        self.change_if(loc, "else", true);
        if let Some(open) = self.skips.last_mut() {
            open.has_else = true;
        }
    }

    #[doc(alias = "_glcpp_parser_skip_stack_pop")]
    fn endif(&mut self, loc: Loc) {
        if self.skips.pop().is_none() {
            self.error(loc, "#endif without #if\n");
        }
    }

    fn line(&mut self, tokens: Option<List>) -> Result<(), Abort> {
        if self.skip() == Skip::No {
            return self.expand_and_read(token::LINE_EXPANDED, tokens, Defined::Keep);
        }
        Ok(())
    }

    fn error_line(&mut self, loc: Loc, text: Text) {
        let text = self.arena.show(text);
        self.error(loc, format_args!("#{text}"));
    }

    fn pragma(&mut self, text: Text) {
        self.output.push(b'#');
        self.output.extend_from_slice(&self.arena[text]);
    }

    /// Defines a macro. The one that was there stays if both are the same.
    #[doc(alias = "_define_object_macro")]
    #[doc(alias = "_define_function_macro")]
    fn define(
        &mut self,
        loc: Loc,
        name: Text,
        parameters: Option<Vec<Text>>,
        replacements: Option<List>,
    ) {
        self.check_macro_name(loc, name);
        let texts = |names: &Option<Vec<Text>>| -> Option<Vec<&[u8]>> {
            let names = names.as_ref()?.iter();
            Some(names.map(|name| &self.arena[*name]).collect())
        };
        let names = texts(&parameters);
        let duplicate = names.as_ref().and_then(|names| {
            let repeated = |(n, name): &(usize, &&[u8])| names[n + 1..].contains(name);
            let (_, name) = names.iter().enumerate().find(repeated)?;
            Some(String::from_utf8_lossy(name).into_owned())
        });

        let key: Box<[u8]> = self.arena[name].into();
        let previous = self.defines.get(&key);
        let same = previous.is_some_and(|previous| {
            names == texts(&previous.parameters)
                && self.arena.same(replacements, previous.replacements)
        });
        let redefined = previous.is_some() && !same;
        if let Some(name) = duplicate {
            self.error(loc, format_args!("Duplicate macro parameter \"{name}\""));
        }
        if same {
            return;
        }
        if redefined {
            let name = self.arena.show(name);
            self.error(loc, format_args!("Redefinition of macro {name}\n"));
        }
        self.defines.insert(
            key,
            Macro {
                parameters,
                replacements,
            },
        );
    }

    #[doc(alias = "_check_for_reserved_macro_name")]
    fn check_macro_name(&mut self, loc: Loc, name: Text) {
        let name = &self.arena[name];
        let is_reserved = name.windows(2).any(|c| c == b"__");
        let is_gl = name.starts_with(b"GL_");
        let is_operator = name == b"defined";
        if is_reserved {
            self.warning(
                loc,
                "Macro names containing \"__\" are reserved for use by the implementation.\n",
            );
        }
        if is_gl {
            self.error(loc, "Macro names starting with \"GL_\" are reserved.\n");
        }
        if is_operator {
            self.error(loc, "\"defined\" cannot be used as a macro name");
        }
    }

    fn undef(&mut self, loc: Loc, name: Text) {
        let name: Box<[u8]> = self.arena[name].into();
        if name.starts_with(b"GL_") {
            self.error(
                loc,
                "Built-in (pre-defined) names beginning with GL_ cannot be undefined.",
            );
        } else if name.windows(2).any(|c| c == b"__") {
            let is_builtin = matches!(&*name, b"__LINE__" | b"__FILE__" | b"__VERSION__");
            let message = " names containing consecutive underscores are reserved.";
            if self.is_gles && self.version >= 300 && is_builtin {
                self.error(loc, "Built-in (pre-defined) names cannot be undefined.");
            } else if self.is_gles && self.version <= 300 {
                self.error(loc, message);
            } else {
                self.warning(loc, message);
            }
        }
        self.defines.remove(&name);
    }

    fn version_line(&mut self, loc: Loc, version: i64, profile: Option<Text>) {
        if self.version_set {
            self.error(loc, "#version must appear on the first line");
        }
        self.set_version(version, profile, true);
    }

    #[doc(alias = "glcpp_parser_resolve_implicit_version")]
    fn implicit_version(&mut self) {
        self.set_version(110, None, false);
    }

    fn add_builtin(&mut self, name: &str, value: i32) {
        // There is always room for the few names that are built in.
        let replacements = self.arena.list_of(Token::int(value.into())).ok();
        self.defines.insert(
            name.as_bytes().into(),
            Macro {
                parameters: None,
                replacements,
            },
        );
    }

    /// The first call sets the version and adds the macros that depend on it.
    #[doc(alias = "_glcpp_parser_handle_version_declaration")]
    fn set_version(&mut self, version: i64, profile: Option<Text>, explicit: bool) {
        if self.version_set {
            return;
        }
        self.version_set = true;
        self.version = version as u32;
        let is_profile = |name: &[u8]| profile.is_some_and(|profile| self.arena[profile] == *name);
        let is_compat = version >= 150 && is_profile(b"compatibility");
        self.is_gles = version == 100 || is_profile(b"es");

        self.add_builtin("DEKO3D", 100);
        self.add_builtin("__VERSION__", version as i32);
        if self.is_gles {
            self.add_builtin("GL_ES", 1);
        } else if is_compat {
            self.add_builtin("GL_compatibility_profile", 1);
        } else if version >= 150 {
            self.add_builtin("GL_core_profile", 1);
        }
        if version >= 130 || self.is_gles {
            self.add_builtin("GL_FRAGMENT_PRECISION_HIGH", 1);
        }
        for name in directive::extension_macros(self.version, self.is_gles) {
            self.add_builtin(&name, 1);
        }
        for function in ["sign", "umul", "udiv", "umod", "idiv", "imod"] {
            self.add_builtin(&format!("__have_builtin_builtin_{function}64"), 1);
        }

        if explicit {
            let _ = write!(self.output, "#version {version}");
            if let Some(profile) = profile {
                self.output.push(b' ');
                self.output.extend_from_slice(&self.arena[profile]);
            }
        }
    }
}

/// Reads digits up to the first other character.
fn parse_integer(text: &[u8], base: u32) -> i64 {
    let digits = text.iter().map_while(|c| char::from(*c).to_digit(base));
    digits.fold(0, |value: i64, digit| {
        value
            .saturating_mul(base.into())
            .saturating_add(digit.into())
    })
}
