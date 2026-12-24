// SPDX-License-Identifier: MIT
// Copyright (c) 2010 Intel Corporation

//! Tokens of the preprocessor and lists of them.

use std::ops::Index;

use uam_ast::Loc;

use super::{TABLES, token};

/// Macros can double a shader with every line, so there has to be an end.
const MAX_NODES: usize = 1 << 22;
const MAX_TEXT: usize = 1 << 26;

/// The text of a token, a range in [`Arena::text`].
#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Data {
    /// The kind says everything.
    None,
    Int(i64),
    Text(Text),
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: u16,
    pub data: Data,
    pub loc: Loc,
}

impl Token {
    pub fn plain(kind: u16) -> Self {
        Self {
            kind,
            data: Data::None,
            loc: Loc::default(),
        }
    }

    pub fn int(value: i64) -> Self {
        Self {
            kind: token::INTEGER,
            data: Data::Int(value),
            loc: Loc::default(),
        }
    }

    pub fn is_space(&self) -> bool {
        self.kind == token::SPACE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeId(u32);

#[derive(Debug)]
pub struct Node {
    pub token: Token,
    pub next: Option<NodeId>,
}

/// A linked list. The expansion of macros puts lists into others while it walks over them, and
/// two lists can share their last nodes.
#[doc(alias = "token_list")]
#[derive(Clone, Copy, Debug, Default)]
pub struct List {
    pub head: Option<NodeId>,
    pub tail: Option<NodeId>,
    /// The last node that is no space. It does not follow every change.
    pub non_space_tail: Option<NodeId>,
}

/// The shader has more tokens or text than we want to keep.
#[derive(Debug)]
pub struct TooLarge;

/// Holds the nodes of all lists and the text of all tokens.
#[derive(Debug)]
pub struct Arena {
    nodes: Vec<Node>,
    /// The source and behind it the text of pasted tokens.
    text: Vec<u8>,
    max_text: usize,
}

impl Index<NodeId> for Arena {
    type Output = Node;

    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }
}

impl Index<Text> for Arena {
    type Output = [u8];

    fn index(&self, text: Text) -> &[u8] {
        &self.text[text.start as usize..][..text.len as usize]
    }
}

impl Arena {
    pub fn new(source: Vec<u8>) -> Self {
        Self {
            nodes: Vec::new(),
            max_text: source.len() + MAX_TEXT,
            text: source,
        }
    }

    pub fn source(&self) -> &[u8] {
        &self.text
    }

    /// For messages.
    pub fn show(&self, text: Text) -> String {
        String::from_utf8_lossy(&self[text]).into_owned()
    }

    fn push(&mut self, node: Node) -> Result<NodeId, TooLarge> {
        if self.nodes.len() >= MAX_NODES {
            return Err(TooLarge);
        }
        self.nodes.push(node);
        Ok(NodeId(self.nodes.len() as u32 - 1))
    }

    pub fn set_next(&mut self, node: NodeId, next: Option<NodeId>) {
        self.nodes[node.0 as usize].next = next;
    }

    pub fn set_token(&mut self, node: NodeId, token: Token) {
        self.nodes[node.0 as usize].token = token;
    }

    /// The first node from `node` on that is no space.
    pub fn skip_spaces(&self, mut node: Option<NodeId>) -> Option<NodeId> {
        while let Some(id) = node
            && self[id].token.is_space()
        {
            node = self[id].next;
        }
        node
    }

    pub fn tokens(&self, list: List) -> impl Iterator<Item = Token> {
        let mut next = list.head;
        std::iter::from_fn(move || {
            let node = &self[next?];
            next = node.next;
            Some(node.token)
        })
    }

    #[doc(alias = "_token_list_append")]
    pub fn append(&mut self, list: &mut List, token: Token) -> Result<(), TooLarge> {
        let node = self.push(Node { token, next: None })?;
        match list.tail {
            Some(tail) if list.head.is_some() => self.set_next(tail, Some(node)),
            _ => list.head = Some(node),
        }
        list.tail = Some(node);
        if !token.is_space() {
            list.non_space_tail = Some(node);
        }
        Ok(())
    }

    pub fn list_of(&mut self, token: Token) -> Result<List, TooLarge> {
        let mut list = List::default();
        self.append(&mut list, token)?;
        Ok(list)
    }

    /// Puts the nodes of `more` behind those of `list`.
    #[doc(alias = "_token_list_append_list")]
    pub fn append_list(&mut self, list: &mut List, more: List) {
        if more.head.is_none() {
            return;
        }
        match list.tail {
            Some(tail) if list.head.is_some() => self.set_next(tail, more.head),
            _ => list.head = more.head,
        }
        list.tail = more.tail;
        list.non_space_tail = more.non_space_tail;
    }

    #[doc(alias = "_token_list_copy")]
    pub fn copy(&mut self, list: List) -> Result<List, TooLarge> {
        let mut copy = List::default();
        let mut next = list.head;
        while let Some(node) = next {
            next = self[node].next;
            self.append(&mut copy, self[node].token)?;
        }
        Ok(copy)
    }

    #[doc(alias = "_token_list_trim_trailing_space")]
    pub fn trim(&mut self, list: &mut List) {
        if let Some(last) = list.non_space_tail {
            self.set_next(last, None);
            list.tail = Some(last);
        }
    }

    /// Whether two definitions of a macro are the same. Space has to be in the same places, but it
    /// does not matter how much.
    #[doc(alias = "_token_list_equal_ignoring_space")]
    pub fn same(&self, a: Option<List>, b: Option<List>) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            let is_empty =
                |list: Option<List>| list.is_none_or(|list| self.skip_spaces(list.head).is_none());
            return is_empty(a) == is_empty(b);
        };
        let (mut a, mut b) = (a.head, b.head);
        loop {
            if a.is_none() {
                b = self.skip_spaces(b);
            }
            if b.is_none() {
                a = self.skip_spaces(a);
            }
            let (Some(node_a), Some(node_b)) = (a, b) else {
                return a.is_none() && b.is_none();
            };
            let (token_a, token_b) = (self[node_a].token, self[node_b].token);
            if token_a.is_space() && token_b.is_space() {
                a = self.skip_spaces(a);
                b = self.skip_spaces(b);
                continue;
            }
            let same_data = match (token_a.data, token_b.data) {
                (Data::Int(a), Data::Int(b)) => a == b,
                (Data::Text(a), Data::Text(b)) => self[a] == self[b],
                _ => true,
            };
            if token_a.kind != token_b.kind || !same_data {
                return false;
            }
            a = self[node_a].next;
            b = self[node_b].next;
        }
    }

    /// Adds the text of a token to `out`.
    #[doc(alias = "_token_print")]
    pub fn print(&self, token: Token, out: &mut Vec<u8>) {
        match token.data {
            Data::Int(value) => out.extend(value.to_string().bytes()),
            Data::Text(text) => out.extend_from_slice(&self[text]),
            Data::None => out.extend_from_slice(spelling(token.kind).as_bytes()),
        }
    }

    /// Makes one token of two.
    #[doc(alias = "_token_paste")]
    pub fn paste(&mut self, a: Token, b: Token) -> Result<Option<Token>, TooLarge> {
        if b.kind == token::PLACEHOLDER {
            return Ok(Some(a));
        }
        if a.kind == token::PLACEHOLDER {
            return Ok(Some(b));
        }
        let punctuator = match (spelling(a.kind), spelling(b.kind)) {
            ("<", "<") => Some(token::LEFT_SHIFT),
            ("<", "=") => Some(token::LESS_OR_EQUAL),
            (">", ">") => Some(token::RIGHT_SHIFT),
            (">", "=") => Some(token::GREATER_OR_EQUAL),
            ("=", "=") => Some(token::EQUAL),
            ("!", "=") => Some(token::NOT_EQUAL),
            ("&", "&") => Some(token::AND),
            ("|", "|") => Some(token::OR),
            _ => None,
        };
        if let Some(kind) = punctuator {
            return Ok(Some(Token {
                loc: a.loc,
                ..Token::plain(kind)
            }));
        }

        let is_number = |token: Token| matches!(token.kind, token::INTEGER | token::INTEGER_STRING);
        // Only digits can stand behind a number.
        let fits = match (a.data, b.data) {
            (Data::None, _) | (_, Data::None) => false,
            _ if !is_number(a) => true,
            (_, Data::Int(value)) => value >= 0,
            (_, Data::Text(text)) => is_number(b) && self[text][0].is_ascii_digit(),
        };
        if !fits {
            return Ok(None);
        }
        let mut text = Vec::new();
        self.print(a, &mut text);
        self.print(b, &mut text);
        if self.text.len() + text.len() > self.max_text {
            return Err(TooLarge);
        }
        let start = self.text.len() as u32;
        self.text.extend_from_slice(&text);
        Ok(Some(Token {
            kind: if is_number(a) {
                token::INTEGER_STRING
            } else {
                a.kind
            },
            data: Data::Text(Text {
                start,
                len: text.len() as u32,
            }),
            loc: a.loc,
        }))
    }
}

/// The text of a token without data.
fn spelling(kind: u16) -> &'static str {
    match kind {
        token::SPACE => " ",
        token::LEFT_SHIFT => "<<",
        token::RIGHT_SHIFT => ">>",
        token::LESS_OR_EQUAL => "<=",
        token::GREATER_OR_EQUAL => ">=",
        token::EQUAL => "==",
        token::NOT_EQUAL => "!=",
        token::AND => "&&",
        token::OR => "||",
        token::PASTE => "##",
        token::PLUS_PLUS => "++",
        token::MINUS_MINUS => "--",
        token::DEFINED => "defined",
        _ => {
            let name = TABLES.names[usize::from(kind)];
            name.strip_prefix('\'').map_or("", |name| &name[..1])
        }
    }
}
