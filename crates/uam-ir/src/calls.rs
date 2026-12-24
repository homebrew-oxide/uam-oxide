// SPDX-License-Identifier: MIT
// Copyright © 2011 Intel Corporation

use std::collections::HashMap;

use uam_types::Type;

use crate::visit::{At, Flow, Visitor, visit_list};
use crate::{Inst, Ir, NodeId, Rvalue, SigId, VarId};

/// Which function calls which, in the order in which they appear.
#[doc(alias = "has_recursion_visitor")]
#[derive(Default)]
pub struct CallGraph {
    numbers: HashMap<SigId, usize>,
    functions: Vec<Function>,
    calls: Vec<(usize, usize)>,
    /// `None` between the functions. Nothing can call what stands there.
    current: Option<usize>,
}

struct Function {
    sig: SigId,
    /// The number of instructions, values and variables.
    size: u64,
}

impl CallGraph {
    pub fn new(ir: &Ir) -> Self {
        let mut graph = Self::default();
        visit_list(&mut graph, ir, ir.body);
        graph
    }

    fn number(&mut self, sig: SigId) -> usize {
        *self.numbers.entry(sig).or_insert_with(|| {
            self.functions.push(Function { sig, size: 0 });
            self.functions.len() - 1
        })
    }

    fn grow(&mut self, by: usize) {
        if let Some(current) = self.current {
            self.functions[current].size += by as u64;
        }
    }

    /// The functions that call themselves, also through others.
    #[doc(alias = "remove_unlinked_functions")]
    pub fn recursive(&self) -> Vec<SigId> {
        let count = self.functions.len();
        let mut callers = vec![Vec::new(); count];
        let mut callees = vec![Vec::new(); count];
        for &(caller, callee) in &self.calls {
            callees[caller].push(callee);
            callers[callee].push(caller);
        }
        // What nobody calls and what calls nobody is in no circle. Without them the same is true
        // for others.
        let mut caller_count: Vec<_> = callers.iter().map(Vec::len).collect();
        let mut callee_count: Vec<_> = callees.iter().map(Vec::len).collect();
        let mut is_removed = vec![false; count];
        let mut open: Vec<_> = (0..count).collect();
        while let Some(function) = open.pop() {
            if is_removed[function] || caller_count[function] != 0 && callee_count[function] != 0 {
                continue;
            }
            is_removed[function] = true;
            for &callee in &callees[function] {
                caller_count[callee] -= 1;
                open.push(callee);
            }
            for &caller in &callers[function] {
                callee_count[caller] -= 1;
                open.push(caller);
            }
        }
        let functions = self.functions.iter().zip(is_removed);
        functions.filter(|f| !f.1).map(|f| f.0.sig).collect()
    }

    /// How many instructions, values and variables all functions have together when each call is a
    /// copy of its function. Functions that call themselves do not count.
    pub fn inlined_size(&self) -> u64 {
        let mut callers = vec![Vec::new(); self.functions.len()];
        let mut callee_count = vec![0; self.functions.len()];
        for &(caller, callee) in &self.calls {
            callers[callee].push(caller);
            callee_count[caller] += 1;
        }
        let mut sizes: Vec<_> = self.functions.iter().map(|f| f.size).collect();
        let mut open: Vec<_> = (0..sizes.len()).filter(|&f| callee_count[f] == 0).collect();
        let mut sum = 0u64;
        while let Some(function) = open.pop() {
            let size = sizes[function];
            sum = sum.saturating_add(size);
            for &caller in &callers[function] {
                sizes[caller] = sizes[caller].saturating_add(size);
                callee_count[caller] -= 1;
                if callee_count[caller] == 0 {
                    open.push(caller);
                }
            }
        }
        sum
    }
}

impl Visitor for CallGraph {
    fn variable(&mut self, _: &Ir, _: VarId) -> Flow {
        self.grow(1);
        Flow::Continue
    }

    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        self.current = Some(self.number(sig));
        // In a copy each parameter is declared and gets its argument.
        self.grow(3 * ir[sig].parameters.len());
        Flow::Continue
    }

    fn leave_signature(&mut self, _: &Ir, _: SigId) -> Flow {
        self.current = None;
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        self.grow(1);
        if let Inst::Call(call) = &ir[node]
            && let Some(caller) = self.current
        {
            let callee = self.number(call.callee);
            self.calls.push((caller, callee));
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &Ir, _: &Rvalue, _: At) -> Flow {
        self.grow(1);
        Flow::Continue
    }
}

/// What the name of a function looks like with its arguments.
#[doc(alias = "prototype_string")]
pub fn prototype(result: Option<Type>, name: &str, types: impl Iterator<Item = Type>) -> String {
    let result = result.map_or(String::new(), |ty| format!("{} ", ty.name));
    let types: Vec<_> = types.map(|ty| ty.name).collect();
    format!("{result}{name}({})", types.join(", "))
}

impl Ir {
    /// What the name of a function looks like with its parameters.
    pub fn prototype(&self, sig: SigId) -> String {
        let types = self[sig].parameters.iter().map(|&p| self[p].ty);
        prototype(Some(self[sig].return_type), self.function_name(sig), types)
    }
}
