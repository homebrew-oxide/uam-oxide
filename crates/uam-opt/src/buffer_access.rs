// SPDX-License-Identifier: MIT
// Copyright (C) 2015 Intel Corporation

//! What the passes for uniform and storage blocks and for shared variables have in common.

use uam_ir::build::{Emitter, add, i2u, mul};
use uam_ir::{Assign, Call, Deref, Function, Inst, Intrinsic, Ir, Rvalue, SigId, VarMode};
use uam_types::{BaseType, MatrixLayout, Packing, StructField, Type};

pub(crate) fn align(value: u32, alignment: u32) -> u32 {
    value.wrapping_add(alignment.wrapping_sub(1)) & !alignment.wrapping_sub(1)
}

fn base_alignment(ty: Type, row_major: bool, packing: Packing) -> u32 {
    if packing == Packing::Std430 {
        ty.std430_base_alignment(row_major)
    } else {
        ty.std140_base_alignment(row_major)
    }
}

fn size(ty: Type, row_major: bool, packing: Packing) -> u32 {
    if packing == Packing::Std430 {
        ty.std430_size(row_major)
    } else {
        ty.std140_size(row_major)
    }
}

/// The distance between two elements of an array.
pub(crate) fn array_stride(element: Type, row_major: bool, packing: Packing) -> u32 {
    if packing == Packing::Std430 {
        element.std430_array_stride(row_major)
    } else {
        align(element.std140_size(row_major), 16)
    }
}

/// The distance between two columns of a matrix, or two rows if it is row major.
#[doc(alias = "link_calculate_matrix_stride")]
fn matrix_stride(matrix: Type, row_major: bool, packing: Packing) -> u32 {
    let items = if row_major {
        matrix.matrix_columns
    } else {
        matrix.vector_elements
    };
    let stride = u32::from(items) * if matrix.is_double() { 8 } else { 4 };
    if packing == Packing::Std430 && items < 3 {
        stride
    } else {
        align(stride, 16)
    }
}

/// Whether the rows of the matrices in something stand behind each other in memory.
#[doc(alias = "is_dereferenced_thing_row_major")]
pub(crate) fn is_row_major(ir: &Ir, value: &Rvalue) -> bool {
    is_part_row_major(ir, value, value.ty())
}

/// Like [`is_row_major`] for a member of `record`.
fn is_member_row_major(ir: &Ir, record: &Rvalue, member: &StructField) -> bool {
    let inner = member.ty.without_array();
    match member.matrix_layout {
        MatrixLayout::Inherited => is_part_row_major(ir, record, member.ty),
        MatrixLayout::ColumnMajor => false,
        MatrixLayout::RowMajor => inner.is_matrix() || inner.is_record(),
    }
}

/// `whole` is the type of the thing that the question is about, `value` is what it is a part of.
fn is_part_row_major(ir: &Ir, mut value: &Rvalue, whole: Type) -> bool {
    let is_record = whole.without_array().is_record();
    let mut matrix = whole.without_array().is_matrix();
    loop {
        matrix |= value.ty().without_array().is_matrix();
        let layout = match value {
            Rvalue::Index(i) => {
                value = &i.array;
                continue;
            }
            Rvalue::Field(f) => {
                value = &f.record;
                match value.ty().members().get(f.field) {
                    Some(member) => member.matrix_layout,
                    None => return false,
                }
            }
            Rvalue::Var(d) => match ir[d.var].data.matrix_layout {
                MatrixLayout::Inherited => return false,
                layout => layout,
            },
            _ => return false,
        };
        match layout {
            MatrixLayout::Inherited => {}
            MatrixLayout::ColumnMajor => return false,
            MatrixLayout::RowMajor => return matrix || is_record,
        }
    }
}

/// Where a part of a variable stands in memory.
#[doc(alias = "setup_buffer_access")]
pub(crate) struct Place {
    /// The part of the offset that is only known when the shader runs.
    pub offset: Rvalue,
    pub const_offset: u32,
    pub row_major: bool,
    /// The matrix, if this is a column of one that is row major.
    pub matrix: Option<Type>,
    /// The outermost member that this is a part of.
    pub member: Option<&'static StructField>,
}

impl Place {
    /// `const_offset` is the offset of the variable.
    pub fn new(ir: &Ir, value: &Rvalue, const_offset: u32, packing: Packing) -> Self {
        let mut place = Self {
            offset: 0u32.into(),
            const_offset,
            row_major: is_row_major(ir, value),
            matrix: None,
            member: None,
        };
        let mut part = value;
        loop {
            part = match part {
                Rvalue::Index(i) => {
                    let array = i.array.ty();
                    if !i.ty.without_array().is_interface() {
                        let scalar = if array.is_64bit() { 8 } else { 4 };
                        let stride = if array.is_vector() {
                            scalar
                        } else if array.is_matrix() && place.row_major {
                            place.matrix = Some(array);
                            scalar
                        } else {
                            array_stride(i.ty, is_row_major(ir, part), packing)
                        };
                        place.add_index(ir, &i.index, stride);
                    }
                    &i.array
                }
                Rvalue::Field(f) => {
                    place.add_member(ir, &f.record, f.field, packing);
                    &f.record
                }
                Rvalue::Swizzle(s) => {
                    place.add_const(u32::from(s.mask.components[0]) * 4);
                    &s.value
                }
                _ => break,
            };
            if !part.is_dereference() {
                break;
            }
        }
        place
    }

    fn add_const(&mut self, offset: u32) {
        self.const_offset = self.const_offset.wrapping_add(offset);
    }

    fn add_index(&mut self, ir: &Ir, index: &Rvalue, stride: u32) {
        let mut index = index.clone();
        if index.ty().base == BaseType::Int {
            index = i2u(index);
        }
        if let Some(index) = index.evaluate(ir) {
            self.add_const(stride.wrapping_mul(index.u32(0)));
        } else {
            let offset = std::mem::replace(&mut self.offset, Rvalue::Error);
            self.offset = add(offset, mul(index, stride));
        }
    }

    fn add_member(&mut self, ir: &Ir, record: &Rvalue, field: usize, packing: Packing) {
        let mut offset = 0u32;
        for (i, member) in record.ty().members().iter().enumerate() {
            let row_major = is_member_row_major(ir, record, member);
            let alignment = base_alignment(member.ty, row_major, packing);
            if member.offset != -1 {
                offset = member.offset as u32;
            }
            offset = align(offset, alignment);
            if i == field {
                self.member = Some(member);
                break;
            }
            offset = offset.wrapping_add(size(member.ty, row_major, packing));
            if member.ty.without_array().is_record() {
                offset = align(offset, alignment);
            }
        }
        self.add_const(offset);
    }
}

/// One read or write of a scalar or a vector.
pub(crate) struct Access {
    /// The part of a temporary that is read or written.
    pub value: Rvalue,
    /// The type of what is in memory.
    pub ty: Type,
    pub offset: Rvalue,
    /// The components of `value`.
    pub mask: u32,
    /// The number of the component if it is only one of a vector.
    pub channel: Option<u8>,
}

/// Splits a read or a write up to scalars and vectors and calls a function for each of them.
#[doc(alias = "emit_access")]
pub(crate) struct Accesses<'a> {
    pub base: Deref,
    pub row_major: bool,
    pub packing: Packing,
    pub is_write: bool,
    pub insert: &'a mut dyn FnMut(&mut Ir, Access),
}

fn full_mask(ty: Type) -> u32 {
    (1 << ty.vector_elements) - 1
}

impl Accesses<'_> {
    /// `matrix` is the matrix that `value` is a column of.
    pub fn emit(
        &mut self,
        ir: &mut Ir,
        value: &Rvalue,
        offset: u32,
        matrix: Option<Type>,
        write_mask: u32,
    ) {
        let ty = value.ty();
        if ty.is_record() {
            let mut member_offset = 0u32;
            for member in ty.members() {
                let part = Rvalue::field(ir.copy_value(value), member.name);
                let alignment = base_alignment(member.ty, self.row_major, self.packing);
                member_offset = align(member_offset, alignment);
                let mask = full_mask(part.ty());
                self.emit(ir, &part, offset.wrapping_add(member_offset), None, mask);
                member_offset =
                    member_offset.wrapping_add(size(member.ty, self.row_major, self.packing));
            }
        } else if let Some(element) = ty.element() {
            let stride = array_stride(element, self.row_major, self.packing);
            for i in 0..ty.length {
                if ir.is_too_large() {
                    return;
                }
                let part = Rvalue::index(ir.copy_value(value), i);
                let offset = offset.wrapping_add(i.wrapping_mul(stride));
                self.emit(ir, &part, offset, None, full_mask(element));
            }
        } else if ty.is_matrix() {
            let stride = if self.row_major {
                if ty.is_double() { 8 } else { 4 }
            } else {
                matrix_stride(ty, false, self.packing)
            };
            for i in 0..u32::from(ty.matrix_columns) {
                let column = Rvalue::index(ir.copy_value(value), i);
                let mask = full_mask(column.ty());
                self.emit(ir, &column, offset.wrapping_add(i * stride), Some(ty), mask);
            }
        } else if let Some(matrix) = matrix.filter(|_| self.row_major) {
            let stride = matrix_stride(matrix, true, self.packing);
            for i in 0..ty.vector_elements {
                if self.is_write && write_mask & 1 << i == 0 {
                    continue;
                }
                let offset = offset.wrapping_add(u32::from(i) * stride);
                let access = Access {
                    value: ir.copy_value(value),
                    ty: ty.scalar_type(),
                    offset: add(self.base, offset),
                    mask: 1 << i,
                    channel: Some(i),
                };
                (self.insert)(ir, access);
            }
        } else {
            let access = Access {
                value: ir.copy_value(value),
                ty,
                offset: add(self.base, offset),
                mask: if self.is_write {
                    write_mask
                } else {
                    full_mask(ty)
                },
                channel: None,
            };
            (self.insert)(ir, access);
        }
    }
}

/// Makes the signature of an intrinsic function. The function stands in no list.
pub(crate) fn intrinsic(
    ir: &mut Ir,
    name: &str,
    result: Type,
    parameters: &[(Type, &str)],
    intrinsic: Intrinsic,
) -> SigId {
    let function = ir.add_function(Function::new(name));
    let sig = ir.add_signature(function, result);
    for &(ty, name) in parameters {
        let parameter = ir.new_var(ty, name, VarMode::FunctionIn);
        ir[sig].parameters.push(parameter);
    }
    ir[sig].is_builtin = true;
    ir[sig].intrinsic = intrinsic;
    sig
}

/// The memory that an atomic function works with.
pub(crate) struct Memory {
    /// The first intrinsic for this memory.
    pub load: Intrinsic,
    /// What stands behind the name of the generic function.
    pub suffix: &'static str,
}

/// Whether the function works on memory of any kind, which its first parameter tells.
pub(crate) fn is_generic_atomic(ir: &Ir, call: &Call) -> bool {
    use Intrinsic::*;
    matches!(call.args.len(), 2 | 3)
        && matches!(
            ir[call.callee].intrinsic,
            GenericAtomicAdd
                | GenericAtomicMin
                | GenericAtomicMax
                | GenericAtomicAnd
                | GenericAtomicOr
                | GenericAtomicXor
                | GenericAtomicExchange
                | GenericAtomicCompSwap
        )
}

/// Makes a call that gets the place in memory with `place` in front of the other parameters.
pub(crate) fn atomic_call(ir: &mut Ir, call: &Call, memory: &Memory, place: Vec<Rvalue>) -> Inst {
    let ty = call.args[0].ty();
    let names = ["block_ref", "offset"];
    let mut parameters: Vec<_> = names[names.len() - place.len()..]
        .iter()
        .map(|&name| (Type::UINT, name))
        .collect();
    parameters.extend(
        ["data1", "data2"]
            .into_iter()
            .take(call.args.len() - 1)
            .map(|name| (ty.scalar_type(), name)),
    );
    let id = ir[call.callee].intrinsic.for_memory(memory.load);
    let name = format!("{}_{}", ir.function_name(call.callee), memory.suffix);
    let callee = intrinsic(ir, &name, ty, &parameters, id.unwrap_or_default());
    let mut args = place;
    args.extend(call.args[1..].iter().map(|arg| ir.copy_value(arg)));
    Inst::Call(Call {
        callee,
        return_deref: call.return_deref.as_ref().map(|d| ir.copy_value(d)),
        args,
        sub_var: None,
    })
}

/// A new temporary for a value and one that has the offset of the value.
pub(crate) fn temporaries(to: &mut Emitter<'_>, ty: Type, offset: Rvalue) -> (Deref, Deref) {
    let value = to.temp(ty);
    let base = to.temp(Type::UINT);
    to.set(base, offset);
    (value, base)
}

/// Writes all rows of `lhs`, like [`Emitter::set`].
pub(crate) fn assign(lhs: Rvalue, rhs: Rvalue) -> Inst {
    let mask = full_mask(lhs.ty());
    Inst::Assign(Assign::with_mask(lhs, rhs, None, mask))
}
