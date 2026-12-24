// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

//! Splits the source into tokens.

use uam_ast::Loc;

use super::tokens::{Data, Text, Token};
use super::{Preprocessor, Skip, Value, token};
use crate::lr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Text,
    Comment,
    /// Behind `#define`.
    Define,
    /// Behind the last token.
    Done,
    /// Behind the `#` of a directive.
    Hash,
    /// Newlines from comments are still to come.
    NewlineCatchup,
}

#[derive(Debug)]
pub struct Lexer {
    position: usize,
    mode: Mode,
    /// The mode around a comment.
    outer: Mode,
    line: i32,
    column: u32,
    pub loc: Loc,
    /// From `#line`, for the next token.
    pub new_line: Option<i32>,
    pub new_source: Option<i32>,
    /// A directive that has to be read even if the lines around it are skipped.
    pub directive: bool,
    version_directive: bool,
    pub space_tokens: bool,
    last_was_newline: bool,
    last_was_space: bool,
    line_is_empty: bool,
    /// Between the name of a macro and the end of its arguments.
    newline_as_space: bool,
    in_control_line: bool,
    parens: i32,
    commented_newlines: u32,
    in_define: bool,
}

impl Lexer {
    pub fn new() -> Self {
        Self {
            position: 0,
            mode: Mode::Text,
            outer: Mode::Text,
            line: 1,
            column: 0,
            loc: lr::START,
            new_line: None,
            new_source: None,
            directive: false,
            version_directive: false,
            space_tokens: true,
            last_was_newline: false,
            last_was_space: false,
            line_is_empty: true,
            newline_as_space: false,
            in_control_line: false,
            parens: 0,
            commented_newlines: 0,
            in_define: false,
        }
    }

    /// Goes over the next `len` bytes.
    #[doc(alias = "YY_USER_ACTION")]
    fn advance(&mut self, len: usize) {
        if let Some(line) = self.new_line.take() {
            self.line = line;
        }
        if let Some(source) = self.new_source.take() {
            self.loc.source = source as u32;
        }
        self.loc.first_column = self.column + 1;
        self.loc.first_line = self.line as u32;
        self.loc.last_line = self.line as u32;
        self.column += len as u32;
        self.loc.last_column = self.column + 1;
        self.position += len;
    }

    fn end_line(&mut self) {
        self.line = self.line.wrapping_add(1);
        self.column = 0;
    }
}

fn run(text: &[u8], accept: impl Fn(u8) -> bool) -> usize {
    text.iter().position(|c| !accept(*c)).unwrap_or(text.len())
}

/// `isspace` in the C locale, which has the vertical tab too.
fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t'..=b'\r')
}

fn is_horizontal_space(c: u8) -> bool {
    is_space(c) && !is_newline(c)
}

fn is_newline(c: u8) -> bool {
    c == b'\n' || c == b'\r'
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn identifier(text: &[u8]) -> usize {
    if text.first().is_some_and(u8::is_ascii_digit) {
        return 0;
    }
    run(text, is_name)
}

/// The length of the newline at the start of `text`, which can have two characters.
pub fn newline(text: &[u8]) -> usize {
    match text {
        [b'\r', b'\n', ..] | [b'\n', b'\r', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => 0,
    }
}

/// The length of a number as the preprocessor sees it, and whether it is an integer.
fn number(text: &[u8]) -> (usize, bool) {
    let mut len = usize::from(text[0] == b'.');
    while let Some(&c) = text.get(len) {
        if matches!(c, b'e' | b'E' | b'p' | b'P') && matches!(text.get(len + 1), Some(b'+' | b'-'))
        {
            len += 2;
        } else if is_name(c) || c == b'.' {
            len += 1;
        } else {
            break;
        }
    }
    let digits = text[..len].strip_suffix(b"u").unwrap_or(&text[..len]);
    let digits = digits
        .strip_suffix(b"U")
        .filter(|_| digits.len() == len)
        .unwrap_or(digits);
    let is_integer = match digits {
        [b'0', b'x' | b'X', hex @ ..] => !hex.is_empty() && hex.iter().all(u8::is_ascii_hexdigit),
        [b'0', octal @ ..] => octal.iter().all(|c| matches!(c, b'0'..=b'7')),
        decimal => decimal.iter().all(u8::is_ascii_digit),
    };
    (len, is_integer)
}

impl Preprocessor {
    /// Counts the token and says whether the parser gets it. Of several spaces it gets one.
    #[doc(alias = "glcpp_lex_update_state_per_token")]
    fn count(&mut self, kind: u16) -> bool {
        if !matches!(kind, token::NEWLINE | token::SPACE | token::HASH_TOKEN)
            && !self.lexer.version_directive
        {
            self.implicit_version();
        }
        let lexer = &mut self.lexer;
        if kind == token::NEWLINE {
            lexer.line_is_empty = true;
        } else if kind != token::SPACE {
            lexer.line_is_empty = false;
        }
        lexer.last_was_newline = kind == token::NEWLINE;
        let repeated = kind == token::SPACE && lexer.last_was_space;
        lexer.last_was_space = kind == token::SPACE;
        !repeated
    }

    fn found(&mut self, kind: u16) -> Option<Token> {
        self.count(kind).then(|| Token::plain(kind))
    }

    /// The next token of the source.
    #[doc(alias = "glcpp_lex")]
    fn lex(&mut self) -> Token {
        if self.lexer.mode == Mode::NewlineCatchup {
            self.lexer.commented_newlines = self.lexer.commented_newlines.saturating_sub(1);
            if self.lexer.commented_newlines == 0 {
                self.lexer.mode = Mode::Text;
            }
            self.count(token::NEWLINE);
            return Token::plain(token::NEWLINE);
        }
        let in_skipped_lines = self.skips.last().is_some_and(|skip| skip.kind != Skip::No);
        let skipping = in_skipped_lines && !self.lexer.directive;
        loop {
            let found = if self.lexer.position < self.source_len {
                self.match_rule(skipping)
            } else if self.lexer.mode == Mode::Done {
                return Token::plain(lr::END);
            } else {
                if self.lexer.mode == Mode::Comment {
                    self.error(self.lexer.loc, "Unterminated comment");
                }
                self.lexer.mode = Mode::Done;
                self.lexer.directive = false;
                self.lexer.version_directive = false;
                if self.lexer.last_was_newline || skipping {
                    None
                } else {
                    self.found(token::NEWLINE)
                }
            };
            if let Some(token) = found {
                return token;
            }
        }
    }

    fn match_rule(&mut self, skipping: bool) -> Option<Token> {
        let start = self.lexer.position;
        let text = &self.arena.source()[start..self.source_len];
        let first = text[0];
        let mode = self.lexer.mode;

        if mode == Mode::Comment {
            let stars = run(text, |c| c == b'*');
            if stars > 0 && text.get(stars) == Some(&b'/') {
                self.lexer.advance(stars + 1);
                self.lexer.mode = self.lexer.outer;
                let space = self.lexer.space_tokens && self.lexer.mode != Mode::Hash && !skipping;
                return if space {
                    self.found(token::SPACE)
                } else {
                    None
                };
            }
            let len = stars + run(&text[stars..], |c| c != b'*' && !is_newline(c));
            let newline = newline(&text[len..]);
            self.lexer.advance(len + newline);
            if newline > 0 {
                self.lexer.end_line();
                self.lexer.commented_newlines += 1;
            }
            return None;
        }

        if text.starts_with(b"//") {
            let len = run(text, |c| !is_newline(c));
            self.lexer.advance(len);
            return None;
        }
        if text.starts_with(b"/*") {
            self.lexer.advance(2);
            self.lexer.outer = mode;
            self.lexer.mode = Mode::Comment;
            return None;
        }

        let newline = newline(text);
        if newline > 0 {
            self.lexer.advance(newline);
            if mode == Mode::Hash {
                self.lexer.mode = Mode::Text;
                self.lexer.space_tokens = false;
            } else {
                self.lexer.mode = if self.lexer.commented_newlines > 0 {
                    Mode::NewlineCatchup
                } else {
                    Mode::Text
                };
                self.lexer.space_tokens = true;
                self.lexer.directive = false;
                self.lexer.version_directive = false;
            }
            self.lexer.end_line();
            return self.found(token::NEWLINE);
        }

        match mode {
            Mode::Hash => return self.match_directive(skipping),
            Mode::Define => return self.match_macro_name(),
            _ => {}
        }

        if is_space(first) {
            self.lexer.advance(1);
            let space = self.lexer.space_tokens && !skipping;
            return if space {
                self.found(token::SPACE)
            } else {
                None
            };
        }
        if first == b'#' && text.get(1) != Some(&b'#') {
            self.lexer.advance(1);
            if self.lexer.line_is_empty {
                self.lexer.mode = Mode::Hash;
                self.lexer.in_define = false;
            }
            return self.found(token::HASH_TOKEN);
        }

        let has_digit =
            first.is_ascii_digit() || first == b'.' && text.get(1).is_some_and(u8::is_ascii_digit);
        let (kind, len) = if has_digit {
            match number(text) {
                (len, true) => (token::INTEGER_STRING, len),
                (len, false) => (token::OTHER, len),
            }
        } else if is_name(first) {
            match identifier(text) {
                len if text[..len] == *b"defined" => (token::DEFINED, len),
                len => (token::IDENTIFIER, len),
            }
        } else {
            match text {
                [b'<', b'<', ..] => (token::LEFT_SHIFT, 2),
                [b'>', b'>', ..] => (token::RIGHT_SHIFT, 2),
                [b'<', b'=', ..] => (token::LESS_OR_EQUAL, 2),
                [b'>', b'=', ..] => (token::GREATER_OR_EQUAL, 2),
                [b'=', b'=', ..] => (token::EQUAL, 2),
                [b'!', b'=', ..] => (token::NOT_EQUAL, 2),
                [b'&', b'&', ..] => (token::AND, 2),
                [b'|', b'|', ..] => (token::OR, 2),
                [b'+', b'+', ..] => (token::PLUS_PLUS, 2),
                [b'-', b'-', ..] => (token::MINUS_MINUS, 2),
                [b'#', b'#', ..] => (token::PASTE, 2),
                _ => match token::from_char(first) {
                    lr::UNDEFINED => {
                        let other = |c| {
                            !is_space(c)
                                && !is_name(c)
                                && c != b'#'
                                && token::from_char(c) == lr::UNDEFINED
                        };
                        (token::OTHER, run(text, other))
                    }
                    punctuator => (punctuator, 1),
                },
            }
        };
        self.lexer.advance(len);
        if skipping {
            return None;
        }
        if kind == token::PASTE && self.is_gles {
            self.error(self.lexer.loc, "Token pasting (##) is illegal in GLES");
        }
        self.found(kind)
            .map(|token| self.with_text(token, start, len))
    }

    /// Adds the text to a token if its kind needs it.
    fn with_text(&self, token: Token, start: usize, len: usize) -> Token {
        let has_text = matches!(
            token.kind,
            token::IDENTIFIER
                | token::INTEGER_STRING
                | token::OTHER
                | token::ERROR_TOKEN
                | token::PRAGMA
                | token::FUNC_IDENTIFIER
                | token::OBJ_IDENTIFIER
        );
        if !has_text {
            return token;
        }
        let text = Text {
            start: start as u32,
            len: len as u32,
        };
        Token {
            data: Data::Text(text),
            ..token
        }
    }

    /// Behind a `#`.
    fn match_directive(&mut self, skipping: bool) -> Option<Token> {
        let start = self.lexer.position;
        let text = &self.arena.source()[start..self.source_len];
        let spaces = run(text, is_horizontal_space);
        if spaces > 0 {
            self.lexer.advance(spaces);
            return None;
        }

        let line = run(text, |c| !is_newline(c));
        let spaces_behind = |word: &[u8]| run(&text[word.len()..], is_horizontal_space);
        let ends = |word: &[u8]| text.get(word.len()).is_some_and(|c| !is_name(*c));
        // A conditional, how long it is and whether its line has to be read. These words do
        // nothing behind a `#define` that is skipped.
        let conditional = match text {
            [b'i', b'f', b'd', b'e', b'f', ..] => Some((token::IFDEF, 5, true)),
            [b'i', b'f', b'n', b'd', b'e', b'f', ..] => Some((token::IFNDEF, 6, true)),
            [b'i', b'f', ..] if ends(b"if") => Some((token::IF, 2, true)),
            [b'e', b'l', b'i', b'f', ..] if ends(b"elif") => Some((token::ELIF, 4, true)),
            [b'e', b'l', b's', b'e', ..] => Some((token::ELSE, 4, false)),
            [b'e', b'n', b'd', b'i', b'f', ..] => Some((token::ENDIF, 5, false)),
            _ => None,
        };
        if let Some((kind, len, directive)) = conditional {
            self.lexer.advance(len);
            if self.lexer.in_define {
                return None;
            }
            self.lexer.mode = Mode::Text;
            self.lexer.directive |= directive;
            self.lexer.space_tokens = false;
            return self.found(kind);
        }

        let (kind, len) = if text.starts_with(b"version") && spaces_behind(b"version") > 0 {
            self.lexer.space_tokens = false;
            self.lexer.version_directive = true;
            (token::VERSION_TOKEN, 7 + spaces_behind(b"version"))
        } else if text.starts_with(b"pragma") || text.starts_with(b"extension") {
            // The lexer of GLSL reads these. An empty pragma is dropped.
            if text.starts_with(b"pragma") {
                let len = 6 + spaces_behind(b"pragma");
                if len == line && len < text.len() {
                    self.lexer.advance(len);
                    self.lexer.mode = Mode::Text;
                    return None;
                }
            }
            (token::PRAGMA, line)
        } else if text.starts_with(b"line") && spaces_behind(b"line") > 0 {
            (token::LINE, 4 + spaces_behind(b"line"))
        } else if text.starts_with(b"error") {
            (token::ERROR_TOKEN, line)
        } else if text.starts_with(b"define") {
            let len = 6 + spaces_behind(b"define");
            self.lexer.advance(len);
            self.lexer.in_define = true;
            if skipping {
                return None;
            }
            self.lexer.mode = Mode::Define;
            self.lexer.space_tokens = false;
            return self.found(token::DEFINE_TOKEN);
        } else if text.starts_with(b"undef") {
            self.lexer.space_tokens = false;
            (token::UNDEF, 5)
        } else {
            self.lexer.advance(1);
            if skipping {
                return None;
            }
            self.lexer.mode = Mode::Text;
            return self.found(token::GARBAGE);
        };
        self.lexer.advance(len);
        self.lexer.mode = Mode::Text;
        if skipping {
            return None;
        }
        self.found(kind)
            .map(|token| self.with_text(token, start, len))
    }

    /// Behind `#define`.
    fn match_macro_name(&mut self) -> Option<Token> {
        let start = self.lexer.position;
        let text = &self.arena.source()[start..self.source_len];
        let spaces = run(text, is_horizontal_space);
        if spaces > 0 {
            self.lexer.advance(spaces);
            return None;
        }
        let name = identifier(text);
        let (kind, len) = if name > 0 {
            match text.get(name) {
                Some(b'(') => (token::FUNC_IDENTIFIER, name),
                _ => (token::OBJ_IDENTIFIER, name),
            }
        } else if text == b"/" {
            self.lexer.advance(1);
            self.error(
                self.lexer.loc,
                "Internal compiler error: Unexpected character: /",
            );
            return None;
        } else {
            // A slash takes the next character with it, even if that is a newline.
            let skip = 1 + usize::from(text[0] == b'/');
            (
                token::INTEGER_STRING,
                skip + run(&text[skip..], |c| !is_space(c)),
            )
        };
        self.lexer.advance(len);
        self.lexer.mode = Mode::Text;
        let token = Token::plain(kind);
        let token = self.with_text(token, start, len);
        if kind == token::INTEGER_STRING
            && let Data::Text(text) = token.data
        {
            let text = self.arena.show(text);
            self.error(
                self.lexer.loc,
                format_args!("#define followed by a non-identifier: {text}"),
            );
        }
        self.count(kind);
        Some(token)
    }

    /// The next token for the parser. While a line of the preprocessor is evaluated, tokens come
    /// from the expanded line instead of the source.
    #[doc(alias = "glcpp_parser_lex")]
    pub fn next(&mut self) -> Token {
        if let Some(tokens) = &mut self.expanded {
            return tokens.next().unwrap_or_else(|| {
                self.expanded = None;
                Token::plain(token::NEWLINE)
            });
        }

        let mut token = self.lex();
        let lexer = &mut self.lexer;
        // The arguments of a macro can go over several lines.
        if lexer.newline_as_space {
            if token.kind == token::from_char(b'(') {
                lexer.parens += 1;
            } else if token.kind == token::from_char(b')') {
                lexer.parens -= 1;
                lexer.newline_as_space = lexer.parens != 0;
            } else if token.kind == token::NEWLINE {
                token = Token::plain(token::SPACE);
            } else if token.kind != token::SPACE && lexer.parens == 0 {
                lexer.newline_as_space = false;
            }
        } else if lexer.in_control_line {
            lexer.in_control_line = token.kind != token::NEWLINE;
        } else if matches!(
            token.kind,
            token::DEFINE_TOKEN
                | token::UNDEF
                | token::IF
                | token::IFDEF
                | token::IFNDEF
                | token::ELIF
                | token::ELSE
                | token::ENDIF
                | token::HASH_TOKEN
        ) {
            lexer.in_control_line = true;
        } else if token.kind == token::IDENTIFIER
            && let Data::Text(name) = token.data
            && self
                .defines
                .get(&self.arena[name])
                .is_some_and(|m| m.parameters.is_some())
        {
            lexer.newline_as_space = true;
            lexer.parens = 0;
        }
        token
    }
}

impl From<Token> for Value {
    fn from(token: Token) -> Self {
        match token.data {
            Data::None => Self::Kind(token.kind),
            Data::Int(value) => Self::Int(value),
            Data::Text(text) => Self::Text(text),
        }
    }
}
