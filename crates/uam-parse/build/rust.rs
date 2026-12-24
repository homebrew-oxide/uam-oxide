// SPDX-License-Identifier: MIT

//! Writes the tables and the actions as Rust.

use std::fmt::{Display, Write};

use crate::grammar::{Grammar, Rule};
use crate::lalr::{Action, State};

fn list<T: Display>(out: &mut String, name: &str, ty: &str, items: impl Iterator<Item = T>) {
    let items: Vec<String> = items.map(|item| item.to_string()).collect();
    let _ = writeln!(out, "    {name}: &[{}], // {ty}", items.join(","));
}

/// Joins the rows of a table and says where each one starts.
fn rows<T>(rows: impl Iterator<Item = Vec<T>>) -> (Vec<usize>, Vec<T>) {
    let mut starts = vec![0];
    let mut all = Vec::new();
    for row in rows {
        all.extend(row);
        starts.push(all.len());
    }
    (starts, all)
}

pub fn write(grammar: &Grammar, states: &[State]) -> String {
    let mut out = String::from("pub static TABLES: Tables = Tables {\n");
    let (starts, actions) = rows(states.iter().map(|state| {
        let actions = state.actions.iter().map(|(token, action)| match action {
            Action::Shift(state) => format!("({token},{state})"),
            Action::Reduce(rule) => format!("({token},-{rule})"),
        });
        actions.collect()
    }));
    list(&mut out, "action_rows", "by state", starts.iter());
    list(
        &mut out,
        "actions",
        "token, and state or negative rule",
        actions.iter(),
    );
    let defaults = states.iter().map(|state| state.default.unwrap_or(0));
    list(
        &mut out,
        "defaults",
        "rule by state, 0 for an error",
        defaults,
    );

    let others = grammar.tokens..grammar.symbols.len();
    let (starts, gotos) = rows(others.map(|symbol| {
        let from = states.iter().enumerate();
        from.filter_map(|(from, state)| Some(format!("({from},{})", state.gotos.get(&symbol)?)))
            .collect()
    }));
    list(
        &mut out,
        "goto_rows",
        "by symbol that is no token",
        starts.iter(),
    );
    list(&mut out, "gotos", "state and next state", gotos.iter());

    let rules = grammar.rules.iter().map(|rule| {
        let recursive = rule.rhs.first() == Some(&rule.lhs) || rule.rhs.last() == Some(&rule.lhs);
        let deeper = rule.rhs.len() > 1 && !(recursive && grammar.symbols[rule.lhs].flat);
        let lhs = rule.lhs - grammar.tokens;
        format!("Rule{{lhs:{lhs},len:{},deeper:{deeper}}}", rule.rhs.len())
    });
    list(&mut out, "rules", "by number", rules);
    let names = grammar.symbols[..grammar.tokens].iter();
    list(
        &mut out,
        "names",
        "of the tokens",
        names.map(|symbol| format!("{:?}", symbol.name)),
    );
    out += "};\n\n";

    out += "#[allow(dead_code)]\npub mod token {\n";
    for (number, symbol) in grammar.symbols[..grammar.tokens].iter().enumerate() {
        if symbol.name.starts_with(|c: char| c.is_ascii_uppercase()) {
            let _ = writeln!(out, "    pub const {}: u16 = {number};", symbol.name);
        }
    }
    out += "\n    /// The number of a token with one character.\n";
    out += "    pub fn from_char(c: u8) -> u16 {\n        match c {\n";
    for (number, symbol) in grammar.symbols[..grammar.tokens].iter().enumerate() {
        if symbol.name.starts_with('\'') {
            let _ = writeln!(out, "            b{} => {number},", symbol.name);
        }
    }
    out += "            _ => crate::lr::UNDEFINED,\n        }\n    }\n}\n\n";

    out += "#[rustfmt::skip]\n#[allow(clippy::all, unused_braces)]\n";
    out += "pub fn reduce(p: &mut Actions, rule: u16, values: &mut Vec<Value>, locs: &[Loc]) -> Result<Value, Abort> {\n";
    out += "    match rule {\n";
    for (number, rule) in grammar.rules.iter().enumerate().skip(1) {
        let _ = writeln!(out, "        {number} => {{ {} }}", action(grammar, rule));
    }
    out += "        _ => unreachable!(\"there is no rule {rule}\"),\n    }\n}\n";
    out
}

fn action(grammar: &Grammar, rule: &Rule) -> String {
    let lhs = &grammar.symbols[rule.lhs];
    let len = rule.rhs.len();
    let mut out = String::new();
    let Some(code) = &rule.action else {
        let _ = write!(out, "values.truncate(values.len() - {});", len.max(1) - 1);
        let value = if lhs.ty.is_some() {
            "Ok(take(values))"
        } else {
            "Ok(Value::None)"
        };
        if lhs.ty.is_none() && len > 0 {
            out += " values.pop();";
        }
        return out + " " + value;
    };

    let mut code = code.clone();
    if code.contains('@') {
        let _ = write!(
            out,
            "let at = &locs[locs.len() - {}..]; ",
            len.max(rule.outer)
        );
    }
    for position in (1..=len).rev() {
        let used = code.contains(&format!("${position}"));
        match &grammar.symbols[rule.rhs[position - 1]].ty {
            Some(ty) if used => {
                let _ = write!(
                    out,
                    "let Value::{ty}(v{position}) = take(values) else {{ unreachable!() }}; "
                );
            }
            _ => {
                assert!(!used, "${position} has no value in {code}");
                out += "values.pop(); ";
            }
        }
        code = code.replace(&format!("${position}"), &format!("v{position}"));
        code = code.replace(&format!("@{position}"), &format!("at[{}]", position - 1));
    }
    for position in 1..=rule.outer {
        code = code.replace(&format!("@{position}"), &format!("at[{}]", position - 1));
    }
    match &lhs.ty {
        Some(ty) => {
            let _ = write!(out, "Ok(Value::{ty}({{ {code} }}))");
        }
        None => {
            let _ = write!(out, "{code}; Ok(Value::None)");
        }
    }
    out
}
