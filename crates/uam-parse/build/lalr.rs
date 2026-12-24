// SPDX-License-Identifier: MIT

//! LALR(1) tables. The sets of lookahead tokens come from the relations of DeRemer and Pennello.

use std::collections::{BTreeMap, HashMap};

use crate::grammar::{Associativity, Grammar};

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Shift(usize),
    Reduce(usize),
}

#[derive(Default)]
pub struct State {
    /// What to do for a token. Tokens that lead to the default reduction are not here.
    pub actions: BTreeMap<usize, Action>,
    pub default: Option<usize>,
    pub gotos: BTreeMap<usize, usize>,
}

/// A set of tokens.
#[derive(Clone, Copy, Default, PartialEq)]
struct Tokens([u64; 4]);

impl Tokens {
    fn insert(&mut self, token: usize) {
        self.0[token / 64] |= 1 << (token % 64);
    }

    fn remove(&mut self, token: usize) {
        self.0[token / 64] &= !(1 << (token % 64));
    }

    fn contains(self, token: usize) -> bool {
        self.0[token / 64] >> (token % 64) & 1 != 0
    }

    /// Returns whether there was something new in `other`.
    fn merge(&mut self, other: Self) -> bool {
        let before = *self;
        for (word, more) in self.0.iter_mut().zip(other.0) {
            *word |= more;
        }
        *self != before
    }
}

/// A rule and how much of it is read.
type Item = (usize, usize);

struct Automaton {
    /// For each state all items, and where each symbol leads.
    states: Vec<(Vec<Item>, BTreeMap<usize, usize>)>,
}

fn automaton(grammar: &Grammar) -> Automaton {
    let mut rules_of = vec![Vec::new(); grammar.symbols.len()];
    for (number, rule) in grammar.rules.iter().enumerate() {
        rules_of[rule.lhs].push(number);
    }
    let close = |mut items: Vec<Item>| {
        let mut seen = vec![false; grammar.symbols.len()];
        let mut next = 0;
        while let Some(&(rule, position)) = items.get(next) {
            next += 1;
            if let Some(&symbol) = grammar.rules[rule].rhs.get(position)
                && !std::mem::replace(&mut seen[symbol], true)
            {
                items.extend(rules_of[symbol].iter().map(|rule| (*rule, 0)));
            }
        }
        items.sort_unstable();
        items.dedup();
        items
    };

    let mut numbers: HashMap<Vec<Item>, usize> = HashMap::from([(vec![(0, 0)], 0)]);
    let mut states = vec![(close(vec![(0, 0)]), BTreeMap::new())];
    let mut next = 0;
    while next < states.len() {
        let mut kernels: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
        for &(rule, position) in &states[next].0 {
            if let Some(&symbol) = grammar.rules[rule].rhs.get(position) {
                kernels
                    .entry(symbol)
                    .or_default()
                    .push((rule, position + 1));
            }
        }
        for (symbol, kernel) in kernels {
            let state = *numbers.entry(kernel).or_insert_with_key(|kernel| {
                states.push((close(kernel.clone()), BTreeMap::new()));
                states.len() - 1
            });
            states[next].1.insert(symbol, state);
        }
        next += 1;
    }
    Automaton { states }
}

/// Adds the sets of all `edges` targets to those of their sources until nothing changes.
fn spread(sets: &mut [Tokens], edges: &[(usize, usize)]) {
    loop {
        let mut changed = false;
        for &(to, from) in edges {
            let set = sets[from];
            changed |= sets[to].merge(set);
        }
        if !changed {
            return;
        }
    }
}

fn nullable(grammar: &Grammar) -> Vec<bool> {
    let mut nullable = vec![false; grammar.symbols.len()];
    loop {
        let mut changed = false;
        for rule in &grammar.rules {
            if !nullable[rule.lhs] && rule.rhs.iter().all(|symbol| nullable[*symbol]) {
                nullable[rule.lhs] = true;
                changed = true;
            }
        }
        if !changed {
            return nullable;
        }
    }
}

/// The tokens that can follow each finished rule in each state.
fn lookaheads(grammar: &Grammar, automaton: &Automaton) -> HashMap<(usize, usize), Tokens> {
    let states = &automaton.states;
    let nullable = nullable(grammar);
    let mut transitions = Vec::new();
    let mut number = HashMap::new();
    for (state, (_, targets)) in states.iter().enumerate() {
        for (&symbol, &target) in targets.iter().filter(|(s, _)| !grammar.is_token(**s)) {
            number.insert((state, symbol), transitions.len());
            transitions.push((state, symbol, target));
        }
    }

    let mut follow = vec![Tokens::default(); transitions.len()];
    let mut reads = Vec::new();
    let mut includes = Vec::new();
    let mut lookback = Vec::new();
    for (index, &(state, symbol, target)) in transitions.iter().enumerate() {
        for &next in states[target].1.keys() {
            if grammar.is_token(next) {
                follow[index].insert(next);
            } else if nullable[next] {
                reads.push((index, number[&(target, next)]));
            }
        }
        for (rule_number, rule) in grammar.rules.iter().enumerate() {
            if rule.lhs != symbol {
                continue;
            }
            let mut at = state;
            for (position, &part) in rule.rhs.iter().enumerate() {
                let rest = &rule.rhs[position + 1..];
                if !grammar.is_token(part) && rest.iter().all(|symbol| nullable[*symbol]) {
                    includes.push((number[&(at, part)], index));
                }
                at = states[at].1[&part];
            }
            lookback.push((at, rule_number, index));
        }
    }
    spread(&mut follow, &reads);
    spread(&mut follow, &includes);

    let mut result: HashMap<(usize, usize), Tokens> = HashMap::new();
    for (state, rule, transition) in lookback {
        result
            .entry((state, rule))
            .or_default()
            .merge(follow[transition]);
    }
    result
}

pub fn tables(grammar: &Grammar) -> Vec<State> {
    let automaton = automaton(grammar);
    let lookaheads = lookaheads(grammar, &automaton);
    let states = automaton.states.iter().enumerate();
    states
        .map(|(number, (items, targets))| {
            let tokens = grammar.symbols[..grammar.tokens].iter().enumerate();
            let finished = items.iter().filter(|(rule, position)| {
                *position == grammar.rules[*rule].rhs.len() && *rule != 0
            });
            let mut reductions: Vec<(usize, Tokens)> = finished
                .map(|(rule, _)| (*rule, lookaheads[&(number, *rule)]))
                .collect();
            let mut state = State::default();
            for (&symbol, &target) in targets {
                if grammar.is_token(symbol) {
                    state.actions.insert(symbol, Action::Shift(target));
                } else {
                    state.gotos.insert(symbol, target);
                }
            }
            // Without a choice the state reduces for every token, even without looking at it.
            if state.actions.is_empty() && reductions.len() == 1 {
                state.default = Some(reductions[0].0);
                return state;
            }

            for (rule, lookahead) in &mut reductions {
                let Some(rule_level) = grammar.rules[*rule].precedence else {
                    continue;
                };
                for (token, symbol) in tokens.clone() {
                    let shifts = matches!(state.actions.get(&token), Some(Action::Shift(_)));
                    let Some((level, associativity)) = symbol.precedence else {
                        continue;
                    };
                    if !shifts || !lookahead.contains(token) {
                        continue;
                    }
                    let reduce = rule_level > level
                        || rule_level == level && associativity == Associativity::Left;
                    if reduce {
                        state.actions.remove(&token);
                    } else {
                        lookahead.remove(token);
                    }
                }
            }
            for (token, symbol) in tokens {
                let mut rules = reductions
                    .iter()
                    .filter(|(_, lookahead)| lookahead.contains(token));
                if let Some((rule, _)) = rules.next() {
                    assert!(
                        rules.next().is_none() && !state.actions.contains_key(&token),
                        "conflict between rules for {}",
                        symbol.name
                    );
                    state.actions.insert(token, Action::Reduce(*rule));
                }
            }

            // The rule for the most tokens is the default one, the first of them if there are several.
            let count = |rule: usize| {
                let actions = state.actions.values();
                actions
                    .filter(|action| **action == Action::Reduce(rule))
                    .count()
            };
            let mut most = 0;
            for (rule, _) in &reductions {
                let count = count(*rule);
                if count > most {
                    most = count;
                    state.default = Some(*rule);
                }
            }
            let default = state.default.map(Action::Reduce);
            state.actions.retain(|_, action| Some(*action) != default);
            state
        })
        .collect()
}
