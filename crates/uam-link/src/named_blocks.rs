// SPDX-License-Identifier: MIT
// Copyright (c) 2013 Intel Corporation

//! Replaces inputs and outputs that are blocks with an instance name by one variable for each
//! member.

use std::collections::HashMap;

use uam_ir::visit::visit_list_mut;
use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_inst, replace_in_value};
use uam_ir::{Deref, Inst, Ir, NodeId, Op, Rvalue, VarId, VarMode, Variable};
use uam_types::Type;

#[doc(alias = "lower_named_interface_blocks")]
pub(crate) fn lower(ir: &mut Ir) {
    let mut members = HashMap::new();
    for node in ir.nodes(ir.body) {
        if let Inst::Variable(var) = ir[node]
            && is_lowered(&ir[var])
        {
            let block = ir[var].ty.without_array();
            let mut position = node;
            let mut vars = Vec::new();
            for index in 0..block.members().len() {
                let member = member_variable(&ir[var], block, index);
                let member = ir.add_var(member);
                let member_node = ir.new_node(Inst::Variable(member));
                ir.insert_after(position, member_node);
                position = member_node;
                vars.push(member);
            }
            ir.remove(node);
            members.insert(var, vars);
        }
    }
    visit_list_mut(&mut Flatten { members }, ir, ir.body);
}

fn is_lowered(var: &Variable) -> bool {
    var.is_interface_instance()
        && !matches!(var.data.mode, VarMode::Uniform | VarMode::ShaderStorage)
}

fn member_variable(block_var: &Variable, block: Type, index: usize) -> Variable {
    let member = &block.members()[index];
    let ty = member_type(block_var.ty, index);
    let mut var = Variable::new(ty, member.name, block_var.data.mode);
    let data = &mut var.data;
    data.location = member.location;
    data.explicit_location = member.location >= 0;
    data.offset = member.offset as u32;
    data.explicit_xfb_offset = member.offset >= 0;
    data.xfb_buffer = member.xfb_buffer as u32;
    data.explicit_xfb_buffer = member.explicit_xfb_buffer;
    data.interpolation = member.interpolation;
    data.centroid = member.centroid;
    data.sample = member.sample;
    data.patch = member.patch;
    data.stream = block_var.data.stream;
    data.how_declared = block_var.data.how_declared;
    data.from_named_ifc_block = true;
    var.init_interface_type(block_var.ty);
    var
}

/// The type of one member, with the dimensions of the array of blocks around it.
#[doc(alias = "process_array_type")]
fn member_type(ty: Type, index: usize) -> Type {
    match ty.element() {
        Some(element) => Type::array(member_type(element, index), ty.length),
        None => ty.members()[index].ty,
    }
}

#[doc(alias = "flatten_named_interface_blocks_declarations")]
struct Flatten {
    /// The new variables of each block.
    members: HashMap<VarId, Vec<VarId>>,
}

impl VisitorMut for Flatten {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Field(field) = value
            && let Some(var) = field.record.variable_referenced()
            && let Some(&member) = self.members.get(&var).and_then(|m| m.get(field.field))
        {
            let block = std::mem::replace(&mut *field.record, Rvalue::Error);
            *value = with_variable(block, ir.deref(member));
        }
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Assign(assign) = inst {
            if let Some(var) = assign.lhs.variable_referenced()
                && ir[var].interface_type().is_some()
            {
                ir[var].data.assigned = true;
            }
            if matches!(assign.lhs, Rvalue::Field(_)) {
                self.replace(ir, &mut assign.lhs, At::read(node));
                if let Some(var) = assign.lhs.variable_referenced() {
                    ir[var].data.assigned = true;
                }
            }
        }
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        replace_in_value(self, ir, value, at);
        if let Rvalue::Expr(e) = value
            && matches!(
                e.op,
                Op::InterpolateAtCentroid | Op::InterpolateAtOffset | Op::InterpolateAtSample
            )
            && let Some(var) = e.operands[0].variable_referenced()
        {
            ir[var].data.must_be_shader_input = true;
        }
        Flow::Continue
    }
}

/// The same indexes into another variable.
#[doc(alias = "process_array_ir")]
fn with_variable(value: Rvalue, var: Deref) -> Rvalue {
    match value {
        Rvalue::Index(index) => Rvalue::index(with_variable(*index.array, var), *index.index),
        _ => var.into(),
    }
}
