// SPDX-License-Identifier: MIT
// Copyright © 2010, 2011 Intel Corporation

//! What can only be checked when the whole shader is there.

use std::collections::HashMap;

use uam_ast::{Extension, Loc};
use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Inst, Ir, NodeId, Op, Rvalue, SigId, VarId, VarMode};
use uam_types::Stage;

use crate::Hir;
use crate::block::is_block_used;

/// Which function calls which, in the order in which they appear.
#[doc(alias = "has_recursion_visitor")]
#[derive(Default)]
struct CallGraph {
    numbers: HashMap<SigId, usize>,
    functions: Vec<SigId>,
    calls: Vec<(usize, usize)>,
    current: usize,
}

impl CallGraph {
    fn number(&mut self, sig: SigId) -> usize {
        *self.numbers.entry(sig).or_insert_with(|| {
            self.functions.push(sig);
            self.functions.len() - 1
        })
    }
}

impl Visitor for CallGraph {
    fn enter_signature(&mut self, _: &Ir, sig: SigId) -> Flow {
        self.current = self.number(sig);
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Call(call) = &ir[node] {
            let callee = self.number(call.callee);
            self.calls.push((self.current, callee));
        }
        Flow::Continue
    }

    fn enter_value(&mut self, _: &Ir, _: &Rvalue, _: At) -> Flow {
        Flow::Skip
    }
}

#[doc(alias = "read_from_write_only_variable_visitor")]
struct WriteOnlyRead(Option<VarId>);

impl Visitor for WriteOnlyRead {
    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        if value
            .as_expr()
            .is_some_and(|e| e.op == Op::SsboUnsizedArrayLength)
        {
            return Flow::Skip;
        }
        let read = value.as_var().filter(|&var| {
            let data = &ir[var].data;
            !at.in_assignee && data.mode == VarMode::ShaderStorage && data.memory_write_only
        });
        if read.is_some() {
            self.0 = read;
            return Flow::Stop;
        }
        Flow::Continue
    }
}

impl Hir<'_> {
    /// Functions that stand for a subroutine can have only one definition.
    #[doc(alias = "verify_subroutine_associated_funcs")]
    pub(crate) fn check_subroutines(&mut self) {
        let has_two = |&&function: &&uam_ir::FuncId| {
            let sigs = &self.ir[function].signatures;
            sigs.iter().filter(|&&sig| self.ir[sig].is_defined).count() > 1
        };
        if let Some(&function) = self.subroutines.iter().find(has_two) {
            let name = self.ir[function].name;
            self.error(
                Loc::default(),
                format_args!(
                    "{} shader contains two or more function definitions with name `{name}', \
                     which is associated with a subroutine type.\n",
                    self.state.stage.name()
                ),
            );
        }
    }

    #[doc(alias = "detect_recursion_unlinked")]
    pub(crate) fn check_recursion(&mut self) {
        let mut graph = CallGraph::default();
        visit_list(&mut graph, &self.ir, self.ir.body);
        let count = graph.functions.len();
        let mut callers = vec![Vec::new(); count];
        let mut callees = vec![Vec::new(); count];
        for (caller, callee) in graph.calls {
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
        for (sig, _) in graph.functions.iter().zip(is_removed).filter(|f| !f.1) {
            let prototype = self.prototype(*sig);
            self.error(
                Loc::default(),
                format_args!("function `{prototype}' has static recursion"),
            );
        }
    }

    /// A fragment shader can write its results in one way only.
    #[doc(alias = "detect_conflicting_assignments")]
    pub(crate) fn check_outputs(&mut self) {
        let (mut color, mut data) = (false, false);
        let (mut second_color, mut second_data) = (false, false);
        let mut own = None;
        for node in self.ir.iter(self.ir.body) {
            let Inst::Variable(var) = self.ir[node] else {
                continue;
            };
            let var = &self.ir[var];
            if !var.data.assigned {
                continue;
            }
            match var.name() {
                "gl_FragColor" => color = true,
                "gl_FragData" => data = true,
                "gl_SecondaryFragColorEXT" => second_color = true,
                "gl_SecondaryFragDataEXT" => second_data = true,
                name if !name.starts_with("gl_")
                    && self.state.stage == Stage::Fragment
                    && var.data.mode == VarMode::ShaderOut =>
                {
                    own = Some(name);
                }
                _ => {}
            }
        }
        let own = own.unwrap_or_default();
        let conflict = if color && data {
            Some(("gl_FragColor", "gl_FragData"))
        } else if color && !own.is_empty() {
            Some(("gl_FragColor", own))
        } else if second_color && second_data {
            Some(("gl_FragSecondaryColorEXT", "gl_FragSecondaryDataEXT"))
        } else if color && second_data {
            Some(("gl_FragColor", "gl_FragSecondaryDataEXT"))
        } else if data && second_color {
            Some(("gl_FragData", "gl_FragSecondaryColorEXT"))
        } else if data && !own.is_empty() {
            Some(("gl_FragData", own))
        } else {
            None
        };
        if let Some((a, b)) = conflict {
            self.error(
                Loc::default(),
                format_args!("fragment shader writes to both `{a}' and `{b}'"),
            );
        }
        if (second_color || second_data) && !self.state.has(Extension::EXT_blend_func_extended) {
            self.error(
                Loc::default(),
                "Dual source blending requires EXT_blend_func_extended",
            );
        }
    }

    /// Takes the members of the built-in `gl_PerVertex` away if the shader uses none of them.
    pub(crate) fn remove_per_vertex_blocks(&mut self, mode: VarMode) {
        let name = if mode == VarMode::ShaderIn {
            "gl_in"
        } else {
            "gl_Position"
        };
        let var = self.symbols.variable(name);
        let Some(block) = var.and_then(|&var| self.ir[var].interface_type()) else {
            return;
        };
        if is_block_used(&self.ir, mode, block) {
            return;
        }
        for node in self.ir.nodes(self.ir.body) {
            if let Inst::Variable(var) = self.ir[node]
                && self.ir[var].interface_type() == Some(block)
                && self.ir[var].data.mode == mode
            {
                self.symbols.disable_variable(self.ir[var].name());
                self.ir.remove(node);
            }
        }
    }

    pub(crate) fn check_write_only_reads(&mut self) {
        let mut v = WriteOnlyRead(None);
        visit_list(&mut v, &self.ir, self.ir.body);
        if let Some(var) = v.0 {
            let name = self.ir[var].name();
            self.error(
                Loc::default(),
                format_args!("Read from write-only variable `{name}'"),
            );
        }
    }
}
