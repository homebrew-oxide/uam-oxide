// SPDX-License-Identifier: MIT
// Copyright (C) 2011 Intel Corporation

//! Splits variables into the parts that have a name of their own outside of the shader, like
//! `lights[2].color`.

use std::collections::HashMap;
use std::fmt::Write;

use uam_ir::Variable;
use uam_types::{MatrixLayout, Packing, StructField, Type};

/// A part of a variable that is a number, a vector, a matrix, something opaque, or an array of one
/// of them.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    pub ty: Type,
    pub name: &'a str,
    pub row_major: bool,
    pub packing: Packing,
    /// Whether it is the last member of its structure or block.
    pub last: bool,
}

/// What [`visit_variable`] and [`visit_type`] call.
#[doc(alias = "program_resource_visitor")]
#[expect(unused_variables, reason = "the names are for the documentation")]
pub trait ResourceVisitor {
    #[doc(alias = "visit_field")]
    fn part(&mut self, part: Part);

    fn enter_record(&mut self, ty: Type, row_major: bool, packing: Packing) {}

    fn leave_record(&mut self, ty: Type, row_major: bool, packing: Packing) {}

    /// The next member has an explicit offset.
    fn set_buffer_offset(&mut self, offset: u32) {}

    /// The number of elements of all arrays around the next part.
    fn set_record_array_count(&mut self, count: u32) {}
}

/// Visits the parts of a structure or block. Names start with `name` if it is not empty.
pub fn visit_type(v: &mut (impl ResourceVisitor + ?Sized), ty: Type, name: &str) {
    let mut walk = Walk {
        v,
        name: name.to_owned(),
        packing: ty.internal_ifc_packing(false),
    };
    walk.visit(ty, false, false, 1, None);
}

/// Visits the parts of a global variable.
pub fn visit_variable(v: &mut (impl ResourceVisitor + ?Sized), var: &Variable) {
    visit_variable_as(v, var, visited_type(var));
}

/// The type that [`visit_variable`] visits. A variable that was a member of a block with a name
/// stands for the whole block.
pub(crate) fn visited_type(var: &Variable) -> Type {
    let block = var.interface_type();
    { block.filter(|_| var.data.from_named_ifc_block) }.unwrap_or(var.ty)
}

/// Visits the parts of a global variable as if it had another type. Structures and arrays of arrays
/// keep the type of the variable.
pub(crate) fn visit_variable_as(v: &mut (impl ResourceVisitor + ?Sized), var: &Variable, ty: Type) {
    let inner = ty.without_array();
    let row_major = var.data.matrix_layout == MatrixLayout::RowMajor;
    let packing = var
        .interface_type()
        .unwrap_or(var.ty)
        .internal_ifc_packing(false);
    let mut walk = Walk {
        v,
        name: var.name().to_owned(),
        packing,
    };
    if inner.is_record() || ty.is_array_of_arrays() {
        walk.visit(var.ty, row_major, false, 1, None);
    } else {
        let mut member = None;
        if inner.is_interface() {
            inner.name().clone_into(&mut walk.name);
            if var.data.from_named_ifc_block {
                member = inner.members().iter().find(|m| m.name == var.name());
            }
        }
        walk.visit(ty, row_major, false, 1, member);
    }
}

struct Walk<'a, V: ?Sized> {
    v: &'a mut V,
    name: String,
    packing: Packing,
}

impl<V: ResourceVisitor + ?Sized> Walk<'_, V> {
    /// `only` is the one member of the block that the variable stands for.
    #[doc(alias = "recursion")]
    fn visit(
        &mut self,
        ty: Type,
        row_major: bool,
        last: bool,
        count: u32,
        only: Option<&StructField>,
    ) {
        let end = self.name.len();
        let inner = ty.without_array();
        if let Some(member) = only.filter(|_| ty.is_interface()) {
            self.name.push('.');
            self.name.push_str(member.name);
            self.visit(member.ty, row_major, false, count, None);
        } else if ty.is_record() || ty.is_interface() {
            if ty.is_record() {
                self.v.enter_record(ty, row_major, self.packing);
            }
            for (i, member) in ty.members().iter().enumerate() {
                if ty.is_interface() && member.offset != -1 {
                    self.v.set_buffer_offset(member.offset as u32);
                }
                if end > 0 {
                    self.name.push('.');
                }
                self.name.push_str(member.name);
                let row_major = member.matrix_layout.row_major(row_major);
                let last = i + 1 == ty.members().len();
                self.visit(member.ty, row_major, last, count, None);
                self.name.truncate(end);
            }
            if ty.is_record() {
                self.v.leave_record(ty, row_major, self.packing);
            }
        } else if let Some(element) = ty
            .element()
            .filter(|element| inner.is_record() || inner.is_interface() || element.is_array())
        {
            let length = ty.length.max(1);
            let count = count.wrapping_mul(length);
            for i in 0..length {
                let _ = write!(self.name, "[{i}]");
                self.visit(element, row_major, i + 1 == ty.length, count, only);
                self.name.truncate(end);
            }
        } else {
            self.v.set_record_array_count(count);
            self.v.part(Part {
                ty,
                name: &self.name,
                row_major,
                packing: self.packing,
                last,
            });
        }
    }
}

/// Counts the parts of types. A few nested arrays of structures are enough for more parts than fit
/// into the memory, so everything that walks over them asks here first.
#[derive(Debug, Default)]
pub(crate) struct PartCounter {
    known: HashMap<Type, u64>,
}

impl PartCounter {
    /// More than this is an error.
    pub const MAX: u64 = 1 << 22;

    pub fn count(&mut self, ty: Type) -> u64 {
        if let Some(&count) = self.known.get(&ty) {
            return count;
        }
        let count = if let Some(element) = ty.element() {
            let inner = ty.without_array();
            if inner.is_record() || inner.is_interface() || element.is_array() {
                u64::from(ty.length.max(1)).saturating_mul(self.count(element))
            } else {
                1
            }
        } else if ty.is_record() || ty.is_interface() {
            let members = ty.members().iter();
            members.fold(0, |sum: u64, m| sum.saturating_add(self.count(m.ty)))
        } else {
            1
        };
        self.known.insert(ty, count);
        count
    }
}
