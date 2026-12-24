// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Finds out which inputs and outputs a shader accesses.

use uam_ir::visit::{At, Flow, Visitor, visit_list, visit_value};
use uam_ir::{Ir, Rvalue, SigId, VarMode, Variable};
use uam_types::slots::varying_slot::{
    BOUNDING_BOX0, BOUNDING_BOX1, PATCH0, TESS_LEVEL_INNER, TESS_LEVEL_OUTER,
};
use uam_types::{Stage, Type};

/// The inputs and outputs that a shader accesses, one bit for each number of
/// [`uam_types::slots`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    pub inputs_read: u64,
    /// The inputs of a vertex shader that take two registers.
    #[doc(alias = "DualSlotInputs")]
    pub dual_slot_inputs: u64,
    pub outputs_written: u64,
    /// The second colors for blending.
    #[doc(alias = "SecondaryOutputsWritten")]
    pub secondary_outputs_written: u64,
    pub patch_inputs_read: u32,
    pub patch_outputs_written: u32,
    pub system_values_read: u64,
}

impl Slots {
    /// Accesses to an array with a constant index count only this element.
    #[doc(alias = "do_set_program_inouts")]
    pub fn of_shader(ir: &Ir, stage: Stage) -> Self {
        let slots = Self::default();
        let mut visitor = SetSlots { slots, stage };
        visit_list(&mut visitor, ir, ir.body);
        visitor.slots
    }
}

#[doc(alias = "ir_set_program_inouts_visitor")]
struct SetSlots {
    slots: Slots,
    stage: Stage,
}

fn is_slot(var: &Variable) -> bool {
    matches!(
        var.data.mode,
        VarMode::ShaderIn | VarMode::ShaderOut | VarMode::SystemValue
    )
}

/// Whether a variable is an array with an element for each vertex.
#[doc(alias = "is_multiple_vertices")]
fn is_per_vertex(stage: Stage, var: &Variable) -> bool {
    !var.data.patch
        && match var.data.mode {
            VarMode::ShaderIn => {
                matches!(stage, Stage::Geometry | Stage::TessCtrl | Stage::TessEval)
            }
            VarMode::ShaderOut => stage == Stage::TessCtrl,
            _ => false,
        }
}

impl SetSlots {
    fn mark(&mut self, var: &Variable, offset: u32, count: u32) {
        let first = var.data.location.wrapping_add(offset as i32);
        for slot in (0..count as i32).map(|i| first.wrapping_add(i)).take(64) {
            let special = [
                TESS_LEVEL_INNER,
                TESS_LEVEL_OUTER,
                BOUNDING_BOX0,
                BOUNDING_BOX1,
            ];
            let is_patch = var.data.patch && !special.contains(&slot);
            let bit = 1u64.wrapping_shl(if is_patch {
                slot.wrapping_sub(PATCH0)
            } else {
                slot
            } as u32);
            let slots = &mut self.slots;
            match var.data.mode {
                VarMode::ShaderIn if is_patch => slots.patch_inputs_read |= bit as u32,
                VarMode::ShaderIn => {
                    slots.inputs_read |= bit;
                    if self.stage == Stage::Vertex && var.ty.without_array().is_dual_slot() {
                        slots.dual_slot_inputs |= bit;
                    }
                }
                VarMode::SystemValue => slots.system_values_read |= bit,
                _ if is_patch => slots.patch_outputs_written |= bit as u32,
                _ if var.data.read_only => {}
                _ => {
                    slots.outputs_written |= bit;
                    if var.data.index > 0 {
                        slots.secondary_outputs_written |= bit;
                    }
                }
            }
        }
    }

    /// The type of the variable for one vertex.
    fn vertex_type(&self, var: &Variable) -> Type {
        let element = var.ty.element().filter(|_| is_per_vertex(self.stage, var));
        element.unwrap_or(var.ty)
    }

    fn is_vertex_input(&self, var: &Variable) -> bool {
        self.stage == Stage::Vertex && var.data.mode == VarMode::ShaderIn
    }

    #[doc(alias = "mark_whole_variable")]
    fn mark_whole(&mut self, var: &Variable) {
        let slots = { self.vertex_type(var) }.count_attribute_slots(self.is_vertex_input(var));
        self.mark(var, 0, slots);
    }

    /// Marks one element or column if the index is constant.
    #[doc(alias = "try_mark_partial_variable")]
    fn mark_element(&mut self, var: &Variable, index: &Rvalue) -> bool {
        let ty = self.vertex_type(var);
        let (count, mut slots) = match ty.element() {
            Some(element) if element.is_matrix() => (ty.length, element.matrix_columns.into()),
            Some(element) if element.is_numeric() || element.is_boolean() => (ty.length, 1),
            None if ty.is_matrix() => (ty.matrix_columns.into(), 1),
            _ => return false,
        };
        let index = index.as_constant().map(|index| index.u32(0));
        let Some(index) = index.filter(|&index| index < count) else {
            return false;
        };
        if !self.is_vertex_input(var) && ty.without_array().is_dual_slot() {
            slots *= 2;
        }
        self.mark(var, index * slots, slots);
        true
    }
}

impl Visitor for SetSlots {
    /// Parameters are no use.
    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        visit_list(self, ir, ir[sig].body);
        Flow::Skip
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, at: At) -> Flow {
        if let Some(var) = value.as_var() {
            if is_slot(&ir[var]) {
                self.mark_whole(&ir[var]);
            }
            return Flow::Continue;
        }
        let Rvalue::Index(outer) = value else {
            return Flow::Continue;
        };
        if let Rvalue::Index(inner) = &*outer.array {
            if let Some(var) = inner.array.as_var()
                && is_per_vertex(self.stage, &ir[var])
                && self.mark_element(&ir[var], &outer.index)
            {
                visit_value(self, ir, &inner.index, at);
                return Flow::Skip;
            }
        } else if let Some(var) = outer.array.as_var() {
            let var = &ir[var];
            if is_per_vertex(self.stage, var) {
                self.mark_whole(var);
                visit_value(self, ir, &outer.index, at);
                return Flow::Skip;
            }
            if is_slot(var) && self.mark_element(var, &outer.index) {
                return Flow::Skip;
            }
        }
        Flow::Continue
    }
}
