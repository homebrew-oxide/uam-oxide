// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::{BTreeSet, HashMap};

use uam_ir::build::Emitter;
use uam_ir::visit::{
    At, Flow, Replace, Visitor, VisitorMut, replace_in_inst, visit_list, visit_list_mut,
    visit_node_mut,
};
use uam_ir::{Assign, Index, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};
use uam_types::Type;

/// Up to this many elements each one gets a variable, like in the original. Above, only the ones
/// that are used do, because an array can have any size.
const MAX_ELEMENTS: u64 = 1 << 16;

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
    let sizes = (arrays.found.iter()).map(|(&var, a)| u64::from(length(ir[var].ty)) * a.writes);
    let all = sizes.sum::<u64>() <= MAX_ELEMENTS;
    for (&var, array) in &mut arrays.found {
        let mut elements = 0..length(ir[var].ty);
        if all {
            array.used.extend(elements);
        } else {
            // One that is not used lets the dead code elimination find something, like the original.
            let unused = elements.find(|i| !array.used.contains(i));
            array.used.extend(unused);
        }
    }
    let mut elements = HashMap::new();
    for (var, array) in arrays.found {
        let Some(node) = ir[var].node else {
            continue;
        };
        let ty = ir[var].ty;
        let ty = ty.element().unwrap_or_else(|| ty.column_type());
        let data = ir[var].data;
        let mut to = Emitter::before(ir, node);
        let parts: Vec<_> = (array.used.into_iter())
            .map(|i| {
                let part = to.temp(ty).var;
                let part_data = &mut to.ir[part].data;
                part_data.memory_read_only = data.memory_read_only;
                part_data.memory_write_only = data.memory_write_only;
                part_data.memory_coherent = data.memory_coherent;
                part_data.memory_volatile = data.memory_volatile;
                part_data.memory_restrict = data.memory_restrict;
                part_data.image_format = data.image_format;
                (i, part)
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
    /// The elements that something uses.
    used: BTreeSet<u32>,
    /// How many times something names all elements: the declaration and copies of the whole array.
    writes: u64,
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
            array.writes += 1;
        }
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::Assign(assign) = &ir[node] {
            let written = assign.whole_variable_written(ir);
            let array = written.filter(|_| assign.lhs.ty().is_array());
            self.in_whole_array_copy = array.is_some();
            if let Some(array) = array.and_then(|var| self.entry(ir, var)) {
                array.writes += 1;
            }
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
            Rvalue::Index(i) if i.index.as_constant().is_some() => {
                if let Some(var) = i.array.as_var() {
                    if let Some(array) = self.entry(ir, var) {
                        array.used.extend(known_element(i));
                    }
                    return Flow::Skip;
                }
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

fn length(ty: Type) -> u32 {
    if ty.is_array() {
        ty.length
    } else {
        ty.matrix_columns.into()
    }
}

/// The number of the element if it is known and there is such an element.
fn known_element(index: &Index) -> Option<u32> {
    let number = index.index.as_constant()?.i32(0);
    let number = u32::try_from(number).ok()?;
    (number < length(index.array.ty())).then_some(number)
}

struct Split {
    /// The variables for the elements, in the order of the elements.
    elements: HashMap<VarId, Vec<(u32, VarId)>>,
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
        let place = known_element(i)
            .and_then(|number| elements.binary_search_by_key(&number, |e| e.0).ok());
        let element = place.map(|i| elements[i].1).unwrap_or_else(|| {
            // Nothing is written behind the end of an array.
            let undefined = ir.new_var(i.ty, "", VarMode::Temporary);
            let declaration = ir.new_node(Inst::Variable(undefined));
            if let Some(first) = elements.first().and_then(|first| ir[first.1].node) {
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
        if assign.lhs.ty().is_array()
            && let Some(elements) = written.and_then(|var| self.elements.get(&var))
        {
            let numbers: Vec<_> = elements.iter().map(|e| e.0).collect();
            for i in numbers {
                if ir.is_too_large() {
                    break;
                }
                let element = |array: &Rvalue| Rvalue::index(ir.copy_value(array), i);
                let copy = Assign::new(
                    element(&assign.lhs),
                    element(&assign.rhs),
                    assign.condition.as_ref().map(|c| ir.copy_value(c)),
                );
                let copy = ir.new_copy(Inst::Assign(copy));
                ir.insert_before(node, copy);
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
