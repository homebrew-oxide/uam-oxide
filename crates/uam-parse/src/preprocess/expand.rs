// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

//! Expansion of macros.

use uam_ast::Loc;

use super::tokens::{Data, List, NodeId, Text, Token, TooLarge};
use super::{Defined, Preprocessor, token};
use crate::lr::Abort;

/// So many calls of macros can stand inside of each other.
const MAX_NESTING: usize = 2000;
const MAX_OUTPUT: usize = 1 << 26;

/// A macro that is not expanded again inside of its own expansion.
#[derive(Debug)]
pub struct Active {
    number: u32,
    name: Text,
    /// The first node behind the expansion.
    marker: Option<NodeId>,
}

/// Why a line cannot be expanded.
enum Failure {
    TooLarge(TooLarge),
    TooDeep(Loc),
}

impl From<TooLarge> for Failure {
    fn from(error: TooLarge) -> Self {
        Self::TooLarge(error)
    }
}

/// What a macro turns into, and the last node that this replaces.
type Expansion = Option<(List, NodeId)>;

/// Where the arguments of a call are.
enum Arguments {
    Found(Vec<List>, NodeId),
    NoCall,
    Unbalanced,
}

impl Preprocessor {
    /// Expands a line and gives it to the parser again, behind a token that says what it is.
    #[doc(alias = "_glcpp_parser_expand_and_lex_from")]
    pub(super) fn expand_and_read(
        &mut self,
        kind: u16,
        tokens: Option<List>,
        mode: Defined,
    ) -> Result<(), Abort> {
        let mut tokens = tokens.unwrap_or_default();
        self.expand(&mut tokens, mode)?;
        let line = self.arena.tokens(tokens).filter(|token| !token.is_space());
        let line: Vec<Token> = std::iter::once(Token::plain(kind)).chain(line).collect();
        self.expanded = Some(line.into_iter());
        Ok(())
    }

    #[doc(alias = "_glcpp_parser_print_expanded_token_list")]
    pub fn print_expanded(&mut self, line: Option<List>) -> Result<(), Abort> {
        if let Some(mut line) = line {
            self.expand(&mut line, Defined::Keep)?;
            self.arena.trim(&mut line);
            for token in self.arena.tokens(line) {
                self.arena.print(token, &mut self.output);
                if self.output.len() > self.source_len + MAX_OUTPUT {
                    break;
                }
            }
            if self.output.len() > self.source_len + MAX_OUTPUT {
                return Err(self.too_large(TooLarge));
            }
        }
        self.output.push(b'\n');
        Ok(())
    }

    fn expand(&mut self, list: &mut List, mode: Defined) -> Result<(), Abort> {
        self.expand_list(list, mode)
            .map_err(|failure| match failure {
                Failure::TooLarge(error) => self.too_large(error),
                Failure::TooDeep(loc) => {
                    self.error(loc, "calls of macros are nested too deep");
                    Abort
                }
            })
    }

    /// Replaces every macro in the list. The walk goes over the replacements too.
    #[doc(alias = "_glcpp_parser_expand_token_list")]
    fn expand_list(&mut self, list: &mut List, mode: Defined) -> Result<(), Failure> {
        let outer = self.active.last().map(|active| active.number);
        self.arena.trim(list);

        let mut previous: Option<NodeId> = None;
        let mut next = list.head;
        // The walk starts at the old first node even if that is replaced here.
        if mode == Defined::Evaluate {
            self.evaluate_defined_in(list)?;
        }
        while let Some(node) = next {
            self.leave_macros_at(node);
            let Some((mut expansion, last)) = self.expand_node(node, mode)? else {
                previous = Some(node);
                next = self.arena[node].next;
                continue;
            };
            if mode == Defined::Evaluate {
                self.evaluate_defined_in(&mut expansion)?;
            }
            let behind = self.arena[last].next;
            let mut inside = Some(node);
            while let Some(node) = inside
                && inside != behind
            {
                self.leave_macros_at(node);
                inside = self.arena[node].next;
            }
            if let Data::Text(name) = self.arena[node].token.data {
                self.active_count += 1;
                self.active.push(Active {
                    number: self.active_count,
                    name,
                    marker: behind,
                });
            }

            let first = expansion.head.or(behind);
            match previous {
                Some(previous) => self.arena.set_next(previous, first),
                None => list.head = first,
            }
            if let Some(tail) = expansion.tail {
                self.arena.set_next(tail, behind);
            }
            if Some(last) == list.tail {
                list.tail = expansion.tail;
            }
            next = first;
        }

        while let Some(active) = self.active.last()
            && Some(active.number) != outer
        {
            self.active.pop();
        }
        list.non_space_tail = list.tail;
        Ok(())
    }

    /// Leaves the macros whose expansion ends in front of `node`.
    fn leave_macros_at(&mut self, node: NodeId) {
        while let Some(active) = self.active.last()
            && active.marker == Some(node)
        {
            self.active.pop();
        }
    }

    #[doc(alias = "_glcpp_parser_expand_node")]
    fn expand_node(&mut self, node: NodeId, mode: Defined) -> Result<Expansion, Failure> {
        let token = self.arena[node].token;
        let Data::Text(name) = token.data else {
            return Ok(None);
        };
        if token.kind != token::IDENTIFIER {
            return Ok(None);
        }
        let number = match &self.arena[name] {
            b"__LINE__" => Some(token.loc.first_line),
            b"__FILE__" => Some(token.loc.source),
            _ => None,
        };
        if let Some(number) = number {
            let number = Token::int((number as i32).into());
            return Ok(Some((self.arena.list_of(number)?, node)));
        }
        let Some(definition) = self.defines.get(&self.arena[name]) else {
            return Ok(None);
        };
        let is_active = |active: &Active| self.arena[active.name] == self.arena[name];
        if self.active.iter().any(is_active) {
            // As another kind of token nobody expands it later.
            let name = Token {
                kind: token::OTHER,
                loc: Loc::default(),
                ..token
            };
            return Ok(Some((self.arena.list_of(name)?, node)));
        }
        if definition.parameters.is_some() {
            return self.expand_call(node, name, mode);
        }
        let expansion = match definition.replacements {
            None => self.arena.list_of(Token::plain(token::SPACE))?,
            Some(replacements) => {
                let mut expansion = self.arena.copy(replacements)?;
                self.apply_pastes(&mut expansion)?;
                expansion
            }
        };
        Ok(Some((expansion, node)))
    }

    #[doc(alias = "_glcpp_parser_expand_function")]
    fn expand_call(
        &mut self,
        node: NodeId,
        name: Text,
        mode: Defined,
    ) -> Result<Expansion, Failure> {
        let loc = self.arena[node].token.loc;
        let (arguments, last) = match self.arguments(node)? {
            Arguments::Found(arguments, last) => (arguments, last),
            Arguments::NoCall => return Ok(None),
            Arguments::Unbalanced => {
                let name = self.arena.show(name);
                self.error(
                    loc,
                    format_args!("Macro {name} call has unbalanced parentheses\n"),
                );
                return Ok(None);
            }
        };
        let definition = &self.defines[&self.arena[name]];
        let parameters = definition.parameters.clone().unwrap_or_default();
        let Some(replacements) = definition.replacements else {
            let space = self.arena.list_of(Token::plain(token::SPACE))?;
            return Ok(Some((space, last)));
        };
        let is_empty_call =
            parameters.is_empty() && arguments.len() == 1 && arguments[0].head.is_none();
        if arguments.len() != parameters.len() && !is_empty_call {
            let name = self.arena.show(name);
            self.error(
                loc,
                format_args!(
                    "Error: macro {name} invoked with {} arguments (expected {})\n",
                    arguments.len(),
                    parameters.len()
                ),
            );
            return Ok(None);
        }

        let mut expansion = List::default();
        let mut next = replacements.head;
        while let Some(node) = next {
            next = self.arena[node].next;
            let token = self.arena[node].token;
            let parameter = match token.data {
                Data::Text(text) if token.kind == token::IDENTIFIER => parameters
                    .iter()
                    .position(|parameter| self.arena[*parameter] == self.arena[text]),
                _ => None,
            };
            match parameter {
                None => self.arena.append(&mut expansion, token)?,
                Some(index) if arguments[index].head.is_none() => {
                    let placeholder = Token::plain(token::PLACEHOLDER);
                    self.arena.append(&mut expansion, placeholder)?;
                }
                Some(index) => {
                    if self.nesting >= MAX_NESTING {
                        return Err(Failure::TooDeep(loc));
                    }
                    let mut argument = self.arena.copy(arguments[index])?;
                    self.nesting += 1;
                    let result = self.expand_list(&mut argument, mode);
                    self.nesting -= 1;
                    result?;
                    self.arena.append_list(&mut expansion, argument);
                }
            }
        }
        self.arena.trim(&mut expansion);
        self.apply_pastes(&mut expansion)?;
        Ok(Some((expansion, last)))
    }

    /// Splits what stands between the parentheses behind `node`.
    #[doc(alias = "_arguments_parse")]
    fn arguments(&mut self, node: NodeId) -> Result<Arguments, TooLarge> {
        let [open, close, comma] = b"(),".map(token::from_char);
        let begin = self.arena.skip_spaces(self.arena[node].next);
        let Some(begin) = begin.filter(|node| self.arena[*node].token.kind == open) else {
            return Ok(Arguments::NoCall);
        };
        let mut arguments = Vec::new();
        let mut argument = List::default();
        let mut parens = 1;
        let mut next = self.arena[begin].next;
        while let Some(node) = next {
            next = self.arena[node].next;
            let token = self.arena[node].token;
            if token.kind == open {
                parens += 1;
            } else if token.kind == close {
                parens -= 1;
                if parens == 0 {
                    arguments.push(argument);
                    return Ok(Arguments::Found(arguments, node));
                }
            }
            if token.kind == comma && parens == 1 {
                self.arena.trim(&mut argument);
                arguments.push(std::mem::take(&mut argument));
            } else if argument.head.is_some() || !token.is_space() {
                self.arena.append(&mut argument, token)?;
            }
        }
        Ok(Arguments::Unbalanced)
    }

    #[doc(alias = "_glcpp_parser_apply_pastes")]
    fn apply_pastes(&mut self, list: &mut List) -> Result<(), TooLarge> {
        let mut next = list.head;
        while let Some(node) = next {
            next = self.arena.skip_spaces(self.arena[node].next);
            let Some(paste) = next else {
                break;
            };
            if self.arena[paste].token.kind != token::PASTE {
                continue;
            }
            let a = self.arena[node].token;
            let Some(other) = self.arena.skip_spaces(self.arena[paste].next) else {
                self.error(
                    a.loc,
                    "'##' cannot appear at either end of a macro expansion\n",
                );
                return Ok(());
            };
            let b = self.arena[other].token;
            match self.arena.paste(a, b)? {
                Some(token) => self.arena.set_token(node, token),
                None => self.paste_error(a, b),
            }
            let behind = self.arena[other].next;
            self.arena.set_next(node, behind);
            if Some(other) == list.tail {
                list.tail = Some(node);
            }
            next = Some(node);
        }
        list.non_space_tail = list.tail;
        Ok(())
    }

    fn paste_error(&mut self, a: Token, b: Token) {
        self.error(a.loc, "");
        let [a, b] = [a, b].map(|token| {
            let mut text = Vec::new();
            self.arena.print(token, &mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        self.messages +=
            &format!("Pasting \"{a}\" and \"{b}\" does not give a valid preprocessing token.\n");
    }

    /// Replaces each `defined` in the list by a number.
    #[doc(alias = "_glcpp_parser_evaluate_defined_in_list")]
    fn evaluate_defined_in(&mut self, list: &mut List) -> Result<(), TooLarge> {
        let mut previous: Option<NodeId> = None;
        let mut next = list.head;
        while let Some(node) = next {
            let found = if self.arena[node].token.kind == token::DEFINED {
                self.evaluate_defined(node)
            } else {
                None
            };
            let mut current = node;
            if let Some((defined, last)) = found {
                let number = self.arena.list_of(Token::int(defined.into()))?;
                let Some(number) = number.head else {
                    return Ok(());
                };
                match previous {
                    Some(previous) => self.arena.set_next(previous, Some(number)),
                    None => list.head = Some(number),
                }
                let behind = self.arena[last].next;
                self.arena.set_next(number, behind);
                if Some(last) == list.tail {
                    list.tail = Some(number);
                }
                current = number;
            }
            previous = Some(current);
            next = self.arena[current].next;
        }
        Ok(())
    }

    /// Reads `defined name` or `defined(name)` from `node` on. Returns whether there is such a
    /// macro and the last node.
    #[doc(alias = "_glcpp_parser_evaluate_defined")]
    fn evaluate_defined(&mut self, node: NodeId) -> Option<(bool, NodeId)> {
        let [open, close] = b"()".map(token::from_char);
        let arena = &self.arena;
        let behind = |node: NodeId| arena.skip_spaces(arena[node].next);
        let name = |node: NodeId| match arena[node].token {
            Token {
                kind: token::IDENTIFIER | token::OTHER,
                data: Data::Text(name),
                ..
            } => Some(name),
            _ => None,
        };
        let found = behind(node).and_then(|first| {
            if arena[first].token.kind != open {
                return Some((name(first)?, first));
            }
            let argument = behind(first)?;
            let name = name(argument)?;
            let last = behind(argument)?;
            (arena[last].token.kind == close).then_some((name, last))
        });
        let Some((name, last)) = found else {
            let loc = arena[node].token.loc;
            self.error(loc, "\"defined\" not followed by an identifier");
            return None;
        };
        Some((self.is_defined(name), last))
    }
}
