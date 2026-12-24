// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

use uam_ast::{ExprKind, Extension, Loc, State, SymbolTable};
use uam_types::types::intern;

use super::keyword::{self, Meaning, Word};
use super::{Value, token};
use crate::lr;

/// The original compares bytes above 127 as negative numbers, and those end a text.
const FIRST_NON_ASCII: u8 = 0x80;

/// How the lexer reads the rest of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Code,
    /// Behind `#version`, `#extension` or a known `#pragma`.
    Directive,
    /// Behind an unknown `#pragma`.
    Ignore,
}

#[derive(Debug)]
pub struct Lexer<'a> {
    text: &'a [u8],
    pos: usize,
    mode: Mode,
    /// Line and column of the next character, both from 0. `#line` can set any number.
    line: u32,
    column: u32,
    /// Where the last token or space was.
    pub loc: Loc,
    /// The next name is the field of a structure or the components of a vector.
    is_field: bool,
}

fn count(text: &[u8], is_part: impl Fn(u8) -> bool) -> usize {
    text.iter().take_while(|c| is_part(**c)).count()
}

fn blanks(text: &[u8]) -> usize {
    count(text, |c| matches!(c, b' ' | b'\t'))
}

fn digits(text: &[u8]) -> usize {
    count(text, |c| c.is_ascii_digit())
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// What the code of the shader is made of. The text is ASCII where this is used.
fn text_of(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap_or_default()
}

/// Reads an integer like `strtoull`, which stops at the largest number.
fn parse_integer(digits: &str, base: u32) -> u64 {
    if digits.is_empty() {
        return 0;
    }
    u64::from_str_radix(digits, base).unwrap_or(u64::MAX)
}

/// The base and the length of the integer at the start, without a suffix.
fn integer(text: &[u8]) -> Option<(u32, usize)> {
    match text {
        [b'0', b'x' | b'X', c, ..] if c.is_ascii_hexdigit() => {
            Some((16, 2 + count(&text[2..], |c| c.is_ascii_hexdigit())))
        }
        [b'0', ..] => Some((8, count(text, |c| matches!(c, b'0'..=b'7')))),
        [b'1'..=b'9', ..] => Some((10, digits(text))),
        _ => None,
    }
}

/// The length of the number with a point or an exponent at the start, without a suffix.
fn float(text: &[u8]) -> Option<usize> {
    let whole = digits(text);
    let mut len = whole;
    if text.get(len) == Some(&b'.') {
        let fraction = digits(&text[len + 1..]);
        if whole + fraction == 0 {
            return None;
        }
        len += 1 + fraction;
    }
    let has_point = len > whole;
    if len > 0 && matches!(text.get(len), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(len + 1), Some(b'+' | b'-')));
        let exponent = digits(&text[len + 1 + sign..]);
        if exponent > 0 {
            return Some(len + 1 + sign + exponent);
        }
    }
    has_point.then_some(len)
}

/// The operators with more than one character, longest first.
const OPERATORS: &[(&[u8], u16)] = &[
    (b"<<=", token::LEFT_ASSIGN),
    (b">>=", token::RIGHT_ASSIGN),
    (b"++", token::INC_OP),
    (b"--", token::DEC_OP),
    (b"<=", token::LE_OP),
    (b">=", token::GE_OP),
    (b"==", token::EQ_OP),
    (b"!=", token::NE_OP),
    (b"&&", token::AND_OP),
    (b"||", token::OR_OP),
    (b"^^", token::XOR_OP),
    (b"<<", token::LEFT_OP),
    (b">>", token::RIGHT_OP),
    (b"*=", token::MUL_ASSIGN),
    (b"/=", token::DIV_ASSIGN),
    (b"+=", token::ADD_ASSIGN),
    (b"%=", token::MOD_ASSIGN),
    (b"&=", token::AND_ASSIGN),
    (b"^=", token::XOR_ASSIGN),
    (b"|=", token::OR_ASSIGN),
    (b"-=", token::SUB_ASSIGN),
];

/// The length and the token of a `#pragma` that means something. `text` starts behind the blanks
/// that follow `pragma`.
fn known_pragma(text: &[u8]) -> Option<(usize, u16)> {
    let word = |at: usize| count(&text[at..], |c| c.is_ascii_alphabetic());
    let mut end = word(0);
    let mut name = text_of(&text[..end]).to_string();
    if name == "STDGL" {
        let start = end + blanks(&text[end..]);
        if start == end {
            return None;
        }
        end = start + word(start);
        name += " ";
        name += text_of(&text[start..end]);
    }
    end += blanks(&text[end..]);
    if text.get(end) != Some(&b'(') {
        return None;
    }
    let start = end + 1 + blanks(&text[end + 1..]);
    end = start + word(start);
    let token = match (name.as_str(), text_of(&text[start..end])) {
        ("debug", "on") => token::PRAGMA_DEBUG_ON,
        ("debug", "off") => token::PRAGMA_DEBUG_OFF,
        ("optimize", "on") => token::PRAGMA_OPTIMIZE_ON,
        ("optimize", "off") => token::PRAGMA_OPTIMIZE_OFF,
        ("warning", "on") => token::PRAGMA_WARNING_ON,
        ("warning", "off") => token::PRAGMA_WARNING_OFF,
        ("STDGL invariant", "all") => token::PRAGMA_INVARIANT_ALL,
        _ => return None,
    };
    end += blanks(&text[end..]);
    (text.get(end) == Some(&b')')).then_some((end + 1, token))
}

impl<'a> Lexer<'a> {
    pub fn new(text: &'a [u8]) -> Self {
        Self {
            text,
            pos: 0,
            mode: Mode::Code,
            line: 0,
            column: 0,
            loc: lr::START,
            is_field: false,
        }
    }

    /// Takes the next `len` characters, which are in one line.
    #[doc(alias = "YY_USER_ACTION")]
    fn advance(&mut self, len: usize) -> &'a [u8] {
        let text = &self.text[self.pos..][..len];
        self.pos += len;
        self.loc.first_line = self.line.wrapping_add(1);
        self.loc.last_line = self.loc.first_line;
        self.loc.first_column = self.column.wrapping_add(1);
        self.column = self.column.wrapping_add(len as u32);
        self.loc.last_column = self.column.wrapping_add(1);
        text
    }

    fn next_line(&mut self) {
        self.advance(1);
        self.line = self.line.wrapping_add(1);
        self.column = 0;
    }

    pub fn next(&mut self, state: &mut State, symbols: &SymbolTable<(), ()>) -> (u16, Value) {
        loop {
            let rest = &self.text[self.pos..];
            let Some(&first) = rest.first() else {
                return (lr::END, Value::None);
            };
            let token = match self.mode {
                Mode::Directive => self.directive_token(rest),
                Mode::Ignore if first == b'\n' => {
                    self.mode = Mode::Code;
                    self.next_line();
                    None
                }
                Mode::Ignore => {
                    self.advance(1);
                    None
                }
                Mode::Code => self.code_token(rest, state, symbols),
            };
            if let Some(token) = token {
                return token;
            }
        }
    }

    fn character(&mut self) -> (u16, Value) {
        let c = self.advance(1)[0];
        let token = if c >= FIRST_NON_ASCII {
            lr::END
        } else {
            token::from_char(c)
        };
        (token, Value::None)
    }

    fn directive_token(&mut self, rest: &'a [u8]) -> Option<(u16, Value)> {
        match rest {
            [b'\n', ..] => {
                self.mode = Mode::Code;
                self.next_line();
                Some((token::EOL, Value::None))
            }
            [b' ' | b'\t' | b'\r', ..] => {
                self.advance(count(rest, |c| matches!(c, b' ' | b'\t' | b'\r')));
                None
            }
            [b'/', b'/', ..] => {
                self.advance(count(rest, |c| c != b'\n'));
                None
            }
            [b':', ..] => {
                self.advance(1);
                Some((token::COLON, Value::None))
            }
            [b'0', ..] => {
                self.advance(1);
                Some((token::INTCONSTANT, Value::Int(0)))
            }
            [b'1'..=b'9', ..] => {
                let number = parse_integer(text_of(self.advance(digits(rest))), 10);
                // The original goes through a signed number of 64 bits.
                let number = number.min(i64::MAX as u64) as i32;
                Some((token::INTCONSTANT, Value::Int(number)))
            }
            [c, ..] if is_name(*c) => {
                let name = text_of(self.advance(count(rest, is_name)));
                Some((token::IDENTIFIER, Value::Name(intern(name))))
            }
            _ => Some(self.character()),
        }
    }

    fn code_token(
        &mut self,
        rest: &'a [u8],
        state: &mut State,
        symbols: &SymbolTable<(), ()>,
    ) -> Option<(u16, Value)> {
        let is_line_start = self.pos == 0 || self.text[self.pos - 1] == b'\n';
        if is_line_start && rest.get(blanks(rest)) == Some(&b'#') {
            let hash = blanks(rest) + 1;
            let start = hash + blanks(&rest[hash..]);
            if let Some(found) = self.directive(rest, start, state) {
                return found;
            }
        }
        match rest[0] {
            b'\n' => {
                self.next_line();
                None
            }
            b' ' | b'\r' | b'\t' => {
                self.advance(count(rest, |c| matches!(c, b' ' | b'\r' | b'\t')));
                None
            }
            b'0'..=b'9' | b'.' => Some(self.number(rest, state)),
            c if is_name(c) => Some(self.word(rest, state, symbols)),
            _ => {
                let mut operators = OPERATORS.iter();
                let Some((text, token)) = operators.find(|(text, _)| rest.starts_with(text)) else {
                    return Some(self.character());
                };
                self.advance(text.len());
                Some((*token, Value::None))
            }
        }
    }

    /// Reads a line with a `#`. `start` is where the text behind it begins.
    fn directive(
        &mut self,
        rest: &'a [u8],
        start: usize,
        state: &State,
    ) -> Option<Option<(u16, Value)>> {
        let text = &rest[start..];
        if text.starts_with(b"\n") {
            self.advance(start);
            return Some(None);
        }
        for (name, token) in [
            (b"version".as_slice(), token::VERSION_TOK),
            (b"extension", token::EXTENSION),
        ] {
            if text.starts_with(name) {
                self.advance(start + name.len());
                self.mode = Mode::Directive;
                return Some(Some((token, Value::None)));
            }
        }
        if let Some(text) = text.strip_prefix(b"line") {
            return self.line_directive(rest, text, state).then_some(None);
        }
        let text = text.strip_prefix(b"pragma")?;
        let len = blanks(text);
        if len == 0 {
            return None;
        }
        let end = rest.len() - text.len() + len;
        if let Some((len, token)) = known_pragma(&text[len..]) {
            self.advance(end + len);
            self.mode = Mode::Directive;
            return Some(Some((token, Value::None)));
        }
        self.advance(end);
        self.mode = Mode::Ignore;
        Some(None)
    }

    /// `#line` with one or two numbers. `text` is what follows the word.
    fn line_directive(&mut self, rest: &'a [u8], text: &'a [u8], state: &State) -> bool {
        let mut numbers = [None; 2];
        let mut text = text;
        for number in &mut numbers {
            let len = blanks(text);
            let Some((base, digits)) = integer(&text[len..]).filter(|_| len > 0) else {
                break;
            };
            let start = if base == 16 { len + 2 } else { len };
            let value = parse_integer(text_of(&text[start..len + digits]), base);
            *number = Some(value.min(i64::MAX as u64));
            text = &text[len + digits..];
        }
        text = &text[blanks(text)..];
        let [Some(line), source] = numbers else {
            return false;
        };
        if !text.starts_with(b"\n") {
            return false;
        }
        self.advance(rest.len() - text.len());
        self.line = (line as u32).wrapping_sub(1);
        // Since GLSL 3.30 the number is the one of the next line, not of the directive.
        if state.is_version(330, 100) {
            self.line = self.line.wrapping_sub(1);
        }
        if let Some(source) = source {
            self.loc.source = source as u32;
        }
        true
    }

    fn number(&mut self, rest: &'a [u8], state: &mut State) -> (u16, Value) {
        if let Some(len) = float(rest) {
            return self.float(rest, len, state);
        }
        let Some((base, len)) = integer(rest) else {
            self.is_field = true;
            self.advance(1);
            return (token::DOT_TOK, Value::None);
        };
        let suffix = match &rest[len..] {
            [b'u', b'l', ..] | [b'U', b'L', ..] => 2,
            [b'u' | b'U' | b'l' | b'L', ..] => 1,
            _ => 0,
        };
        let text = text_of(self.advance(len + suffix));
        let digits = if base == 16 { 2..len } else { 0..len };
        let value = parse_integer(&text[digits], base);
        let is_uint = text.contains(['u', 'U']);
        let is_long = text.ends_with(['l', 'L']);

        if is_long && !is_uint && base == 10 && value > i64::MAX as u64 + 1 {
            let message = format_args!(
                "signed literal value `{text}' is interpreted as {}",
                value as i64
            );
            state.warning(self.loc, message);
        } else if !is_long && value > u32::MAX.into() {
            let message = format_args!("literal value `{text}' out of range");
            if state.is_version(130, 300) {
                state.error(self.loc, message);
            } else {
                state.warning(self.loc, message);
            }
        } else if base == 10 && !is_uint && value as u32 > i32::MAX as u32 + 1 {
            let message = format_args!(
                "signed literal value `{text}' is interpreted as {}",
                value as i32
            );
            state.warning(self.loc, message);
        }
        let constant = |token, kind| (token, Value::Constant(kind));
        match (is_long, is_uint) {
            (true, true) => constant(token::UINT64CONSTANT, ExprKind::Uint64(value)),
            (true, false) => constant(token::INT64CONSTANT, ExprKind::Int64(value as i64)),
            (false, true) => constant(token::UINTCONSTANT, ExprKind::Uint(value as u32)),
            (false, false) => (token::INTCONSTANT, Value::Int(value as i32)),
        }
    }

    fn float(&mut self, rest: &'a [u8], len: usize, state: &mut State) -> (u16, Value) {
        // Digits, a point and an exponent are always a number for Rust too.
        let value: f64 = text_of(&rest[..len]).parse().unwrap_or_default();
        if matches!(&rest[len..], [b'l', b'f', ..] | [b'L', b'F', ..]) {
            self.advance(len + 2);
            if !state.is_version(400, 0) && !state.has(Extension::ARB_gpu_shader_fp64) {
                return (token::ERROR_TOK, Value::None);
            }
            let constant = ExprKind::Double(value.to_bits());
            return (token::DOUBLECONSTANT, Value::Constant(constant));
        }
        let has_suffix = matches!(&rest[len..], [b'f' | b'F', ..]);
        self.advance(len + usize::from(has_suffix));
        if has_suffix && !state.is_version(120, 300) {
            state.warning(self.loc, "Float suffixes are invalid in GLSL 1.10");
        }
        // The original rounds twice.
        let constant = ExprKind::Float((value as f32).to_bits());
        (token::FLOATCONSTANT, Value::Constant(constant))
    }

    fn word(
        &mut self,
        rest: &'a [u8],
        state: &mut State,
        symbols: &SymbolTable<(), ()>,
    ) -> (u16, Value) {
        let word = text_of(self.advance(count(rest, is_name)));
        match keyword::find(state, word) {
            Word::Keyword(Meaning::Token(token)) => return (token, Value::None),
            Word::Keyword(Meaning::Type(ty)) => return (token::BASIC_TYPE_TOK, Value::Type(ty)),
            Word::Keyword(Meaning::Bool(value)) => {
                return (token::BOOLCONSTANT, Value::Constant(ExprKind::Bool(value)));
            }
            Word::Reserved => {
                let message = format_args!("illegal use of reserved word `{word}'");
                state.error(self.loc, message);
                return (token::ERROR_TOK, Value::None);
            }
            Word::Name => {}
        }
        if state.es_shader && word.len() > 1024 {
            let message = format_args!("Identifier `{word}' exceeds 1024 characters");
            state.error(self.loc, message);
        }
        // Without its extension this type is always a name, even behind a point.
        if word == "samplerExternalOES" {
            return (token::IDENTIFIER, Value::Name(intern(word)));
        }
        (self.classify(word, symbols), Value::Name(intern(word)))
    }

    #[doc(alias = "classify_identifier")]
    fn classify(&mut self, name: &str, symbols: &SymbolTable<(), ()>) -> u16 {
        if std::mem::take(&mut self.is_field) {
            token::FIELD_SELECTION
        } else if symbols.variable(name).is_some() || symbols.function(name).is_some() {
            token::IDENTIFIER
        } else if symbols.ty(name).is_some() {
            token::TYPE_IDENTIFIER
        } else {
            token::NEW_IDENTIFIER
        }
    }
}
