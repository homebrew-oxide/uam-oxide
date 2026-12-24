// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Luca Barbieri

use uam_ir::build::{Emitter, less};
use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut, visit_value_mut,
};
use uam_ir::{Assign, Constant, Deref, Inst, Ir, NodeId, Rvalue, VarId, VarMode};
use uam_types::BaseType;

use crate::vec_index::compare_index_block;

/// Replaces an index into an output that is only known when the shader runs. Each element is read
/// or written with a condition.
///
/// The original can also do this for inputs, uniforms and temporaries, which is not switched on.
pub fn lower_variable_index_to_cond_assign(ir: &mut Ir) -> bool {
    let mut progress = false;
    loop {
        let mut v = VariableIndex { progress: false };
        let body = ir.body;
        visit_list_mut(&mut v, ir, body);
        if !v.progress {
            return progress;
        }
        progress = true;
    }
}

struct VariableIndex {
    progress: bool,
}

fn has_variable_index(value: &Rvalue) -> bool {
    matches!(value, Rvalue::Index(i)
        if (i.array.ty().is_array() || i.array.ty().is_matrix())
            && i.index.as_constant().is_none())
}

#[doc(alias = "storage_type_needs_lowering")]
fn is_lowered(ir: &Ir, value: &Rvalue) -> bool {
    value
        .variable_referenced()
        .is_some_and(|var| matches!(ir[var].data.mode, VarMode::ShaderOut | VarMode::SystemValue))
}

/// The first part of something that is written that has an index that is not known.
fn find_variable_index(value: &mut Rvalue) -> Option<&mut Rvalue> {
    if has_variable_index(value) {
        return Some(value);
    }
    value
        .operands_mut()
        .into_iter()
        .find_map(find_variable_index)
}

/// Uses a number in the place of the index.
#[doc(alias = "deref_replacer")]
struct ReplaceIndex {
    index: VarId,
    number: u32,
}

impl VisitorMut for ReplaceIndex {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        if value.as_var() == Some(self.index) {
            *value = self.number.into();
        }
    }
}

/// Reads or writes the elements of one array.
#[doc(alias = "switch_generator")]
struct Elements<'a> {
    node: NodeId,
    /// The value with the index in it.
    base: &'a Rvalue,
    index: Deref,
    /// The variable that gets the element, or the one with the new value.
    value: Deref,
    /// The components that are written.
    write_mask: Option<u32>,
}

impl Elements<'_> {
    #[doc(alias = "assignment_generator")]
    fn element(&self, to: &mut Emitter<'_>, number: u32, condition: Option<Rvalue>) {
        let mut element = to.ir.copy_value(self.base);
        let mut replace = ReplaceIndex {
            index: self.index.var,
            number,
        };
        visit_value_mut(&mut replace, to.ir, &mut element, At::read(self.node));
        to.emit(Inst::Assign(match self.write_mask {
            Some(mask) => Assign::with_mask(element, self.value, condition, mask),
            None => {
                let mask = (1 << self.value.ty.vector_elements) - 1;
                Assign::with_mask(self.value, element, condition, mask)
            }
        }));
    }

    #[doc(alias = "linear_sequence")]
    fn each(&self, to: &mut Emitter<'_>, begin: u32, end: u32) {
        if begin == end {
            return;
        }
        let mut first = begin;
        if self.write_mask.is_none() {
            self.element(to, begin, None);
            first += 1;
        }
        for i in (first..end).step_by(4) {
            let count = (end - i).min(4);
            let conditions = compare_index_block(to, self.index, i, count);
            for j in 0..count {
                let condition = if count == 1 {
                    conditions.into()
                } else {
                    Rvalue::swizzle(conditions, [j as u8, 0, 0, 0], 1)
                };
                self.element(to, i + j, Some(condition));
            }
        }
    }

    fn generate(&self, to: &mut Emitter<'_>, begin: u32, end: u32) {
        if end - begin <= 4 {
            return self.each(to, begin, end);
        }
        let middle = begin + (end - begin) / 2;
        let number: Constant = if self.index.ty.base == BaseType::Uint {
            middle.into()
        } else {
            (middle as i32).into()
        };
        let (then, otherwise) = (to.ir.new_list(), to.ir.new_list());
        self.generate(&mut Emitter::end(to.ir, then), begin, middle);
        self.generate(&mut Emitter::end(to.ir, otherwise), middle, end);
        to.emit(Inst::If(less(self.index, number), then, otherwise));
    }
}

/// How many elements there are, and the index in a variable of its own.
fn take_index(to: &mut Emitter<'_>, value: &mut Rvalue) -> Option<(u32, Deref)> {
    let Rvalue::Index(i) = value else {
        return None;
    };
    let ty = i.array.ty();
    let length = if ty.is_array() {
        ty.length
    } else {
        ty.matrix_columns.into()
    };
    let original = std::mem::replace(&mut *i.index, Rvalue::Error);
    let index = to.temp(original.ty());
    to.set(index, original);
    *i.index = index.into();
    Some((length, index))
}

impl VisitorMut for VariableIndex {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if at.in_assignee || !has_variable_index(value) || !is_lowered(ir, value) {
            return;
        }
        let mut to = Emitter::before(ir, at.node);
        let result = to.temp(value.ty());
        if let Some((length, index)) = take_index(&mut to, value) {
            let elements = Elements {
                node: at.node,
                base: value,
                index,
                value: result,
                write_mask: None,
            };
            elements.generate(&mut to, 0, length);
        }
        *value = result.into();
        self.progress = true;
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        replace_in_inst(self, ir, node, inst);
        let Inst::Assign(assign) = inst else {
            return Flow::Continue;
        };
        let Some(found) = find_variable_index(&mut assign.lhs) else {
            return Flow::Continue;
        };
        if !is_lowered(ir, found) {
            return Flow::Continue;
        }
        let mut to = Emitter::before(ir, node);
        let rhs = std::mem::replace(&mut assign.rhs, Rvalue::Error);
        let value = to.temp(rhs.ty());
        to.set(value, rhs);
        if let Some((length, index)) = take_index(&mut to, found) {
            let elements = Elements {
                node,
                base: &assign.lhs,
                index,
                value,
                write_mask: Some(assign.write_mask),
            };
            if let Some(condition) = assign.condition.take() {
                let (then, otherwise) = (to.ir.new_list(), to.ir.new_list());
                elements.generate(&mut Emitter::end(to.ir, then), 0, length);
                to.emit(Inst::If(condition, then, otherwise));
            } else {
                elements.generate(&mut to, 0, length);
            }
        }
        ir.remove(node);
        self.progress = true;
        Flow::Continue
    }
}
