// SPDX-License-Identifier: MIT
// Copyright (c) 2013 Marek Olšák

//! Replaces `gl_FragData` by one output for each element.

use uam_ir::visit::visit_list_mut;
use uam_ir::visit::{At, Flow, Replace, Visitor, VisitorMut, replace_in_inst, visit_list};
use uam_ir::{Inst, Ir, NodeId, Rvalue, VarId, VarMode};
use uam_types::context::MAX_DRAW_BUFFERS;
use uam_types::slots::frag_result::DATA0;
use uam_types::{BaseType, Type};

/// The elements that the shader writes, if all indexes are known.
#[doc(alias = "varying_info_visitor")]
#[derive(Default)]
struct FindArray {
    array: Option<VarId>,
    used: u32,
    keep: bool,
}

impl Visitor for FindArray {
    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        match value {
            Rvalue::Index(index) => {
                let Some(id) = value.variable_referenced() else {
                    return Flow::Continue;
                };
                let var = &ir[id];
                let ty = var.ty.without_array();
                if var.data.mode != VarMode::ShaderOut
                    || !var.ty.is_array()
                    || var.name() != "gl_FragData"
                {
                    return Flow::Continue;
                }
                self.array = Some(id);
                self.keep |= ty.base != BaseType::Float || ty.is_matrix();
                // With `gl_FragData[2].y` the original adds the output with the number of the
                // component too, and crashes if nothing else adds the right one.
                for value in [value, &*index.array] {
                    if let Rvalue::Index(index) = value {
                        match index.index.as_constant() {
                            Some(index) => self.used |= 1u32.wrapping_shl(index.u32(0)),
                            None => self.keep = true,
                        }
                    }
                }
                return Flow::Skip;
            }
            Rvalue::Var(deref) => {
                let var = &ir[deref.var];
                self.keep |= var.data.mode == VarMode::ShaderOut
                    && var.ty.is_array()
                    && var.data.location == DATA0
                    && var.data.index == 0;
            }
            _ => {}
        }
        Flow::Continue
    }
}

#[doc(alias = "lower_fragdata_array")]
pub(crate) fn lower(ir: &mut Ir) {
    let mut find = FindArray::default();
    visit_list(&mut find, ir, ir.body);
    let Some(array) = find.array.filter(|_| !find.keep) else {
        return;
    };
    let mut elements = [None; MAX_DRAW_BUFFERS as usize];
    for (i, element) in elements.iter_mut().enumerate().rev() {
        if find.used & 1 << i != 0 {
            let name = format!("gl_out_FragData{i}");
            let var = ir.new_var(Type::VEC4, &name, VarMode::ShaderOut);
            ir[var].data.location = DATA0 + i as i32;
            ir[var].data.explicit_location = true;
            let node = ir.new_node(Inst::Variable(var));
            ir.push_head(ir.body, node);
            *element = Some(var);
        }
    }
    let mut replace = ReplaceArray { array, elements };
    visit_list_mut(&mut replace, ir, ir.body);
}

#[doc(alias = "replace_varyings_visitor")]
struct ReplaceArray {
    array: VarId,
    elements: [Option<VarId>; MAX_DRAW_BUFFERS as usize],
}

impl VisitorMut for ReplaceArray {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Index(index) = value
            && index.array.as_var() == Some(self.array)
            && let Some(index) = index.index.as_constant()
            && let Some(Some(element)) = self.elements.get(index.u32(0) as usize)
        {
            *value = ir.deref(*element).into();
        }
    }

    fn variable(&mut self, ir: &mut Ir, var: VarId) -> Flow {
        if var == self.array
            && let Some(node) = ir[var].node
        {
            ir.remove(node);
        }
        Flow::Continue
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        replace_in_inst(self, ir, node, inst);
        if let Inst::Assign(assign) = inst {
            self.replace(ir, &mut assign.lhs, At::read(node));
        }
        Flow::Continue
    }
}
