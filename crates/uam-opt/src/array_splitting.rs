// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::build::Emitter;
use uam_ir::visit::{
    At, Flow, Replace, Visitor, VisitorMut, replace_in_inst, visit_list, visit_list_mut,
    visit_node_mut,
};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};

/// Replaces arrays and matrices whose elements are only used one by one, with known numbers, by a
/// variable for each element. `linked` tells whether no other shader uses the global ones.
pub fn optimize_split_arrays(ir: &mut Ir, linked: bool) -> bool {
    let mut arrays = Arrays::default();
    visit_list(&mut arrays, ir, ir.body);
    if !linked {
        for node in ir.iter(ir.body) {
            if let Inst::Variable(var) = ir[node] {
                arrays.found.remove(&var);
            }
        }
    }
    arrays
        .found
        .retain(|_, array| array.declared && !array.whole);
    if arrays.found.is_empty() {
        return false;
    }
    let mut elements = HashMap::new();
    for var in arrays.found.into_keys() {
        let Some(node) = ir[var].node else {
            continue;
        };
        let ty = ir[var].ty;
        let (ty, count) = match ty.element() {
            Some(element) => (element, ty.length),
            None => (ty.column_type(), ty.matrix_columns.into()),
        };
        let data = ir[var].data;
        let mut to = Emitter::before(ir, node);
        let parts: Vec<_> = (0..count)
            .map(|_| {
                let part = to.temp(ty).var;
                let part_data = &mut to.ir[part].data;
                part_data.memory_read_only = data.memory_read_only;
                part_data.memory_write_only = data.memory_write_only;
                part_data.memory_coherent = data.memory_coherent;
                part_data.memory_volatile = data.memory_volatile;
                part_data.memory_restrict = data.memory_restrict;
                part_data.image_format = data.image_format;
                part
            })
            .collect();
        ir.remove(node);
        elements.insert(var, parts);
    }
    let body = ir.body;
    visit_list_mut(&mut Split { elements }, ir, body);
    true
}

#[derive(Default)]
struct Array {
    declared: bool,
    /// Whether something uses it as a whole or with an index that is not known.
    whole: bool,
}

#[derive(Default)]
struct Arrays {
    found: HashMap<VarId, Array>,
    in_whole_array_copy: bool,
}

impl Arrays {
    fn entry(&mut self, ir: &Ir, var: VarId) -> Option<&mut Array> {
        let ty = ir[var].ty;
        let splittable = matches!(ir[var].data.mode, VarMode::Auto | VarMode::Temporary)
            && (ty.is_array() || ty.is_matrix())
            && !ty.is_unsized_array()
            && !ty.is_array_of_arrays();
        splittable.then(|| self.found.entry(var).or_default())
    }

    fn use_whole(&mut self, ir: &Ir, var: VarId) {
        if let Some(array) = self.entry(ir, var) {
            array.whole = true;
        }
    }
}

impl Visitor for Arrays {
    fn variable(&mut self, ir: &Ir, var: VarId) -> Flow {
        if let Some(array) = self.entry(ir, var) {
            array.declared = true;
        }
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Assign(assign) = &ir[node] {
            self.in_whole_array_copy =
                assign.lhs.ty().is_array() && assign.whole_variable_written(ir).is_some();
        }
        Flow::Continue
    }

    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Assign(_) = ir[node] {
            self.in_whole_array_copy = false;
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        match value {
            // A copy of a whole array becomes a copy of each element.
            Rvalue::Var(d) if !(at.in_assignee && self.in_whole_array_copy) => {
                self.use_whole(ir, d.var);
            }
            Rvalue::Index(i) if i.array.as_var().is_some() && i.index.as_constant().is_some() => {
                return Flow::Skip;
            }
            _ => {}
        }
        Flow::Continue
    }

    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        visit_list(self, ir, ir[sig].body);
        Flow::Skip
    }
}

struct Split {
    elements: HashMap<VarId, Vec<VarId>>,
}

impl VisitorMut for Split {
    const REPLACE: Replace = Replace::Leave;

    #[doc(alias = "split_deref")]
    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        let Rvalue::Index(i) = value else {
            return;
        };
        let Some(elements) = i.array.as_var().and_then(|var| self.elements.get(&var)) else {
            return;
        };
        let index = i.index.as_constant().map_or(-1, |c| c.i32(0));
        let element = usize::try_from(index).ok().and_then(|i| elements.get(i));
        let element = element.copied().unwrap_or_else(|| {
            // Nothing is written behind the end of an array.
            let undefined = ir.new_var(i.ty, "", VarMode::Temporary);
            let declaration = ir.new_node(Inst::Variable(undefined));
            if let Some(first) = elements.first().and_then(|&first| ir[first].node) {
                ir.insert_before(first, declaration);
            }
            undefined
        });
        *value = ir.deref(element).into();
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        };
        let written = assign.whole_variable_written(ir);
        if assign.lhs.ty().is_array() && written.is_some_and(|var| self.elements.contains_key(&var))
        {
            for i in 0..assign.lhs.ty().length {
                let element = |array: &Rvalue| Rvalue::index(ir.copy_value(array), i);
                let copy = Assign::new(
                    element(&assign.lhs),
                    element(&assign.rhs),
                    assign.condition.as_ref().map(|c| ir.copy_value(c)),
                );
                let copy = Emitter::before(ir, node).emit(Inst::Assign(copy));
                visit_node_mut(self, ir, copy);
            }
            ir.remove(node);
            return Flow::Continue;
        }
        self.replace(ir, &mut assign.lhs, At::read(node));
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }
}
