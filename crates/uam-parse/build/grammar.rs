// SPDX-License-Identifier: MIT

//! Reads a grammar. The format is the one of Bison, with Rust in the actions:
//!
//! - `$1` is the value and `@1` the location of the first symbol. An action is an expression and
//!   gives the value of the rule. It can leave with `?` to end the parser.
//! - `%token` lists all tokens in the order of their numbers.
//! - `%flat` names the symbols that hold a list or a number. A rule for one of them that begins or
//!   ends with the symbol itself does not make the tree deeper.

use std::collections::HashMap;

pub struct Symbol {
    pub name: String,
    /// The variant of the value.
    pub ty: Option<String>,
    pub precedence: Option<(u32, Associativity)>,
    pub flat: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Associativity {
    Left,
    Right,
}

pub struct Rule {
    pub lhs: usize,
    pub rhs: Vec<usize>,
    pub precedence: Option<u32>,
    pub action: Option<String>,
    /// How many symbols in front of the rule the action sees, if it stands in the middle of one.
    pub outer: usize,
}

pub struct Grammar {
    /// The tokens, then the other symbols.
    pub symbols: Vec<Symbol>,
    pub tokens: usize,
    /// The first one is `$accept: start $end`.
    pub rules: Vec<Rule>,
}

#[derive(Debug, PartialEq)]
enum Word {
    Directive(String),
    Type(String),
    Name(String),
    Action(String),
    Mark(char),
}

fn words(text: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let end =
            |more: fn(char) -> bool| rest[1..].find(|c| !more(c)).map_or(rest.len(), |n| n + 1);
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '%';
        let len = match first {
            '/' => rest.find('\n').unwrap_or(rest.len()),
            '%' => {
                let len = end(is_name);
                words.push(Word::Directive(rest[1..len].into()));
                len
            }
            '<' => {
                let len = end(|c| c != '>') + 1;
                words.push(Word::Type(rest[1..len - 1].into()));
                len
            }
            '\'' => {
                words.push(Word::Name(rest[..3].into()));
                3
            }
            '{' => {
                let mut depth = 0;
                let len = rest.find(|c| {
                    depth += (c == '{') as i32 - (c == '}') as i32;
                    depth == 0
                });
                let len = len.expect("an action ends") + 1;
                words.push(Word::Action(rest[1..len - 1].trim().into()));
                len
            }
            ':' | '|' | ';' => {
                words.push(Word::Mark(first));
                1
            }
            _ => {
                let len = end(is_name);
                words.push(Word::Name(rest[..len].into()));
                len
            }
        };
        rest = rest[len..].trim_start();
    }
    words
}

#[derive(Default)]
struct Builder {
    symbols: Vec<Symbol>,
    numbers: HashMap<String, usize>,
}

impl Builder {
    fn symbol(&mut self, name: &str) -> usize {
        *self.numbers.entry(name.into()).or_insert_with(|| {
            self.symbols.push(Symbol {
                name: name.into(),
                ty: None,
                precedence: None,
                flat: false,
            });
            self.symbols.len() - 1
        })
    }
}

pub fn parse(text: &str) -> Grammar {
    let (head, body) = text
        .split_once("%%")
        .expect("%% stands in front of the rules");
    let mut builder = Builder::default();
    for name in ["$end", "error", "$undefined"] {
        builder.symbol(name);
    }

    let mut directive = String::new();
    let mut ty = None;
    let mut level = 0;
    let mut tokens = 0;
    for word in words(head) {
        match word {
            Word::Directive(name) => {
                level += (name == "left" || name == "right") as u32;
                directive = name;
                ty = None;
            }
            Word::Type(name) => ty = Some(name),
            Word::Name(name) => {
                let symbol = builder.symbol(&name);
                match directive.as_str() {
                    "token" => {
                        tokens = symbol + 1;
                        builder.symbols[symbol].ty = ty.clone();
                    }
                    "type" => builder.symbols[symbol].ty = ty.clone(),
                    "flat" => builder.symbols[symbol].flat = true,
                    "left" => {
                        builder.symbols[symbol].precedence = Some((level, Associativity::Left));
                    }
                    "right" => {
                        builder.symbols[symbol].precedence = Some((level, Associativity::Right));
                    }
                    other => panic!("unknown directive %{other}"),
                }
            }
            other => panic!("unexpected {other:?} in front of the rules"),
        }
    }

    let accept = builder.symbol("$accept");
    let mut rules = vec![Rule {
        lhs: accept,
        rhs: Vec::new(),
        precedence: None,
        action: None,
        outer: 0,
    }];
    let words = words(body);
    let mut words = words.into_iter().peekable();
    while let Some(word) = words.next() {
        let Word::Name(lhs) = word else {
            panic!("expected a rule, not {word:?}");
        };
        let lhs = builder.symbol(&lhs);
        if rules.len() == 1 {
            rules[0].rhs = vec![lhs, 0];
        }
        assert_eq!(words.next(), Some(Word::Mark(':')));
        loop {
            let mut rhs = Vec::new();
            let mut precedence = None;
            let mut action: Option<String> = None;
            let end = loop {
                let word = words.next().expect("a rule ends with a semicolon");
                // An action in front of a symbol is a rule of its own.
                if !matches!(word, Word::Mark(_))
                    && let Some(code) = action.take()
                {
                    let middle = builder.symbol(&format!("@{}", rules.len()));
                    rules.push(Rule {
                        lhs: middle,
                        rhs: Vec::new(),
                        precedence: None,
                        action: Some(code),
                        outer: rhs.len(),
                    });
                    rhs.push(middle);
                }
                match word {
                    Word::Name(name) => rhs.push(builder.symbol(&name)),
                    Word::Action(code) => action = Some(code),
                    Word::Directive(name) if name == "prec" => {
                        let Some(Word::Name(token)) = words.next() else {
                            panic!("%prec needs a token");
                        };
                        let token = builder.symbol(&token);
                        precedence = builder.symbols[token].precedence;
                    }
                    Word::Mark(mark) => break mark,
                    other => panic!("unexpected {other:?} in a rule"),
                }
            };
            let last_token = rhs.iter().rev().find(|symbol| **symbol < tokens);
            let precedence = precedence.or_else(|| builder.symbols[*last_token?].precedence);
            rules.push(Rule {
                lhs,
                rhs,
                precedence: precedence.map(|(level, _)| level),
                action,
                outer: 0,
            });
            match end {
                '|' => {}
                ';' => break,
                _ => panic!("unexpected {end} in a rule"),
            }
        }
    }
    let grammar = Grammar {
        symbols: builder.symbols,
        tokens,
        rules,
    };
    grammar.check();
    grammar
}

impl Grammar {
    fn check(&self) {
        for (number, symbol) in self.symbols.iter().enumerate().skip(self.tokens) {
            let has_rule = self.rules.iter().any(|rule| rule.lhs == number);
            assert!(has_rule, "{} has no rule", symbol.name);
        }
        for rule in &self.rules[1..] {
            let lhs = &self.symbols[rule.lhs];
            if rule.action.is_none() && lhs.ty.is_some() {
                let first = rule
                    .rhs
                    .first()
                    .and_then(|first| self.symbols[*first].ty.as_ref());
                assert_eq!(
                    first,
                    lhs.ty.as_ref(),
                    "a rule for {} has no value",
                    lhs.name
                );
            }
        }
    }

    pub fn is_token(&self, symbol: usize) -> bool {
        symbol < self.tokens
    }
}
