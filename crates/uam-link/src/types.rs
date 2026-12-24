// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Changes of types behind the front end, when the sizes of all arrays are known.

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Ir, Rvalue, VarId, VarMode, Variable};
use uam_types::{Stage, StructField, Type};

use crate::Log;

/// Gives a value the type of the variable or the value that it is a part of. The parts of `value`
/// have to be right already.
#[doc(alias = "deref_type_updater")]
fn update(ir: &Ir, value: &mut Rvalue) {
    match value {
        Rvalue::Var(deref) => deref.ty = ir[deref.var].ty,
        Rvalue::Index(index) => {
            if let Some(element) = index.array.ty().element() {
                index.ty = element;
            }
        }
        Rvalue::Field(field) => {
            if let Some(member) = field.record.ty().members().get(field.field) {
                field.ty = member.ty;
            }
        }
        _ => {}
    }
}

/// Gives all accesses the types that their variables have now.
pub(crate) struct UpdateTypes;

impl VisitorMut for UpdateTypes {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        update(ir, value);
        Flow::Continue
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        update(ir, value);
        Flow::Continue
    }
}

/// Gives arrays without a size as many elements as the shader uses.
#[doc(alias = "array_sizing_visitor")]
pub(crate) fn size_arrays(ir: &mut Ir) {
    let mut sizes = SizeArrays::default();
    visit_list_mut(&mut sizes, ir, ir.body);
    for (block, vars) in sizes.unnamed {
        fix_unnamed_block(ir, block, &vars);
    }
}

#[derive(Default)]
struct SizeArrays {
    /// The variables of each block without an instance name, in the order of the members.
    unnamed: HashMap<Type, Vec<Option<VarId>>>,
}

impl VisitorMut for SizeArrays {
    fn variable(&mut self, ir: &mut Ir, id: VarId) -> Flow {
        let var = &mut ir[id];
        if !var.data.from_ssbo_unsized_array {
            size_array(
                &mut var.ty,
                var.data.max_array_access,
                &mut var.data.implicit_sized_array,
            );
        }
        let inner = var.ty.without_array();
        if inner.is_interface() {
            if inner.members().iter().any(|m| m.ty.is_unsized_array()) {
                let block = sized_block(inner, var);
                var.change_interface_type(Some(block));
                var.ty = with_element(var.ty, block);
            }
        } else if let Some(block) = var.interface_type()
            && let Some(member) = block.field_index(var.name())
        {
            let vars = self.unnamed.entry(block);
            vars.or_insert_with(|| vec![None; block.members().len()])[member] = Some(id);
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        UpdateTypes.enter_value(ir, value, at)
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        UpdateTypes.leave_value(ir, value, at)
    }
}

#[doc(alias = "fixup_type")]
fn size_array(ty: &mut Type, max_access: i32, implicitly: &mut bool) {
    if let Some(element) = ty.element().filter(|_| ty.is_unsized_array()) {
        *ty = Type::array(element, max_access.wrapping_add(1) as u32);
        *implicitly = true;
    }
}

/// The same array type with another innermost element.
#[doc(alias = "update_interface_members_array")]
fn with_element(ty: Type, new: Type) -> Type {
    match ty.element() {
        Some(element) => Type::array(with_element(element, new), ty.length),
        None => new,
    }
}

fn same_block_with(block: Type, members: &[StructField]) -> Type {
    Type::interface_instance(members, block.packing, block.row_major, block.name())
}

#[doc(alias = "resize_interface_members")]
fn sized_block(block: Type, var: &Variable) -> Type {
    let mut members = block.members().to_vec();
    let count = members.len();
    let last_stays = var.is_in_shader_storage_block();
    for (i, member) in members.iter_mut().enumerate() {
        if !(last_stays && i + 1 == count) {
            let accesses = var.max_ifc_array_access.as_ref();
            let access = accesses.and_then(|a| a.get(i)).copied().unwrap_or(-1);
            size_array(&mut member.ty, access, &mut member.implicit_sized_array);
        }
    }
    same_block_with(block, &members)
}

/// Gives a block the types that its members have as variables.
#[doc(alias = "fixup_unnamed_interface_type")]
fn fix_unnamed_block(ir: &mut Ir, block: Type, vars: &[Option<VarId>]) {
    let mut members = block.members().to_vec();
    for (member, var) in members.iter_mut().zip(vars) {
        if let Some(var) = *var {
            member.ty = ir[var].ty;
        }
    }
    if members != block.members() {
        let block = same_block_with(block, &members);
        for var in vars.iter().flatten() {
            ir[*var].change_interface_type(Some(block));
        }
    }
}

/// Gives the inputs that have an element for each vertex the number of vertices as size.
#[doc(alias = "array_resize_visitor")]
pub(crate) fn resize_inputs(ir: &mut Ir, stage: Stage, vertices: u32, log: &mut Log) {
    let body = ir.body;
    let mut resize = ResizeInputs {
        stage,
        vertices,
        log,
    };
    visit_list_mut(&mut resize, ir, body);
}

struct ResizeInputs<'a> {
    stage: Stage,
    vertices: u32,
    log: &'a mut Log,
}

impl VisitorMut for ResizeInputs<'_> {
    fn variable(&mut self, ir: &mut Ir, var: VarId) -> Flow {
        let var = &mut ir[var];
        let Some(element) = var.ty.element() else {
            return Flow::Continue;
        };
        if var.data.mode != VarMode::ShaderIn || var.data.patch {
            return Flow::Continue;
        }
        if self.stage == Stage::Geometry {
            let size = var.ty.length;
            if !var.data.implicit_sized_array && size != 0 && size != self.vertices {
                self.log.error(&format!(
                    "size of array {} declared as {size}, but number of input vertices is {}\n",
                    var.name(),
                    self.vertices
                ));
                return Flow::Continue;
            }
            if var.data.max_array_access >= self.vertices as i32 {
                self.log.error(&format!(
                    "{} shader accesses element {} of {}, but only {} input vertices\n",
                    self.stage.name(),
                    var.data.max_array_access,
                    var.name(),
                    self.vertices
                ));
                return Flow::Continue;
            }
        }
        var.ty = Type::array(element, self.vertices);
        var.data.max_array_access = self.vertices as i32 - 1;
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        UpdateTypes.enter_value(ir, value, at)
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        UpdateTypes.leave_value(ir, value, at)
    }
}
