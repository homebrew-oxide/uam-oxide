// SPDX-License-Identifier: MIT

//! Runs the tables that the build script makes from a grammar.

use uam_ast::Loc;

/// The end of the input.
pub const END: u16 = 0;
/// A character that no rule has.
pub const UNDEFINED: u16 = 2;

/// So many symbols can wait for the end of their rule, and so deep can the tree get. Recursive
/// functions of the compiler rely on it.
#[doc(alias = "YYMAXDEPTH")]
const MAX_DEPTH: usize = 10_000;

pub struct Rule {
    pub lhs: u16,
    pub len: u8,
    /// The value of the rule is a node around its parts.
    pub deeper: bool,
}

pub struct Tables {
    pub action_rows: &'static [u16],
    pub actions: &'static [(u16, i16)],
    pub defaults: &'static [u16],
    pub goto_rows: &'static [u16],
    pub gotos: &'static [(u16, u16)],
    pub rules: &'static [Rule],
    pub names: &'static [&'static str],
}

impl Tables {
    fn row(&self, state: u16) -> &'static [(u16, i16)] {
        let state = usize::from(state);
        let range = self.action_rows[state]..self.action_rows[state + 1];
        &self.actions[usize::from(range.start)..usize::from(range.end)]
    }

    fn goto(&self, state: u16, symbol: u16) -> u16 {
        let symbol = usize::from(symbol);
        let range = self.goto_rows[symbol]..self.goto_rows[symbol + 1];
        let row = &self.gotos[usize::from(range.start)..usize::from(range.end)];
        let found = row.binary_search_by_key(&state, |(from, _)| *from);
        row[found.expect("the symbol can follow in this state")].1
    }
}

/// The parser gave up. The reason is in the messages.
#[derive(Debug)]
pub struct Abort;

/// The part around the tables: where tokens come from and what a rule does.
pub trait Parser {
    type Value;
    const TABLES: &'static Tables;

    /// The next token and its value.
    fn next_token(&mut self) -> (u16, Self::Value);

    /// Where the last token was.
    fn loc(&self) -> Loc;

    /// Takes the values of the rule from the end of `values` and returns the one of its symbol.
    /// `locs` ends with the locations of the rule.
    fn reduce(
        &mut self,
        rule: u16,
        values: &mut Vec<Self::Value>,
        locs: &[Loc],
    ) -> Result<Self::Value, Abort>;

    fn syntax_error(&mut self, message: &str);
}

/// Where the text starts.
pub const START: Loc = Loc {
    source: 0,
    first_line: 1,
    first_column: 1,
    last_line: 1,
    last_column: 1,
};

/// The location of a rule. It never has a source number.
#[doc(alias = "YYLLOC_DEFAULT")]
fn span(locs: &[Loc], len: usize) -> Loc {
    let end = locs[locs.len() - 1];
    if len == 0 {
        return Loc {
            source: 0,
            first_line: end.last_line,
            first_column: end.last_column,
            ..end
        };
    }
    Loc {
        source: 0,
        ..Loc::range(locs[locs.len() - len], end)
    }
}

/// Only names of a few expected tokens make a message better.
fn syntax_error(tables: &Tables, state: u16, token: u16) -> String {
    let name = |token: u16| tables.names[usize::from(token)];
    let mut message = format!("syntax error, unexpected {}", name(token));
    let expected = tables.row(state);
    if expected.len() <= 4 {
        for (index, (token, _)) in expected.iter().enumerate() {
            message += if index == 0 { ", expecting " } else { " or " };
            message += name(*token);
        }
    }
    message
}

/// Reads tokens until the end of the text or the first error.
#[doc(alias = "yyparse")]
pub fn parse<P: Parser>(parser: &mut P) -> Result<(), Abort> {
    let tables = P::TABLES;
    let mut states = vec![0];
    let mut values = Vec::new();
    let mut depths: Vec<usize> = Vec::new();
    let mut locs = vec![START];
    let mut lookahead = None;
    loop {
        let state = states[states.len() - 1];
        if states.len() >= MAX_DEPTH || depths.last().is_some_and(|depth| *depth > MAX_DEPTH) {
            parser.syntax_error("memory exhausted");
            return Err(Abort);
        }

        // A state that does the same for every token must not ask for one: what the rule does can
        // change how the lexer reads it.
        let row = tables.row(state);
        let mut action = None;
        if !row.is_empty() {
            let (token, _) = lookahead.get_or_insert_with(|| parser.next_token());
            let found = row.binary_search_by_key(token, |(token, _)| *token);
            action = found.ok().map(|index| row[index].1);
        }
        let rule = match action {
            Some(next) if next > 0 => {
                let (token, value) = lookahead.take().expect("a token was read");
                if token == END {
                    return Ok(());
                }
                states.push(next as u16);
                values.push(value);
                depths.push(0);
                locs.push(parser.loc());
                continue;
            }
            Some(rule) => rule.unsigned_abs(),
            None => tables.defaults[usize::from(state)],
        };
        if rule == 0 {
            let (token, _) = lookahead.get_or_insert_with(|| parser.next_token());
            let message = syntax_error(tables, state, *token);
            parser.syntax_error(&message);
            return Err(Abort);
        }

        let info = &tables.rules[usize::from(rule)];
        let len = usize::from(info.len);
        let loc = span(&locs, len);
        let value = parser.reduce(rule, &mut values, &locs)?;
        let depth = depths.drain(depths.len() - len..).max().unwrap_or(0);
        states.truncate(states.len() - len);
        locs.truncate(locs.len() - len);
        let next = tables.goto(states[states.len() - 1], info.lhs);
        states.push(next);
        values.push(value);
        depths.push(depth + usize::from(info.deeper));
        locs.push(loc);
    }
}
