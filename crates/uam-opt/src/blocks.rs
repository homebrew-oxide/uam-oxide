// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

use uam_ir::build::{Emitter, add, div, i2u, max2, mul, sub, u2i};
use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_inst, replace_in_value, visit_list_mut,
};
use uam_ir::{Assign, Block, Call, Inst, Intrinsic, Ir, NodeId, Op, Rvalue, VarId};
use uam_types::{Packing, Type};

use crate::buffer_access::{
    Access, Accesses, Memory, Place, array_stride, assign, atomic_call, intrinsic,
    is_generic_atomic, is_row_major, temporaries,
};

/// Replaces reads and writes of variables in blocks by loads and stores with an offset.
///
/// The blocks are the ones that the shader uses. The location of a variable that is in a block
/// without an instance name is the number of the member.
pub fn lower_ubo_reference(ir: &mut Ir, uniform_blocks: &[Block], storage_blocks: &[Block]) {
    loop {
        let mut v = BlockReferences {
            uniform_blocks,
            storage_blocks,
            progress: false,
        };
        let body = ir.body;
        visit_list_mut(&mut v, ir, body);
        if !v.progress {
            break;
        }
    }
}

struct BlockReferences<'a> {
    uniform_blocks: &'a [Block],
    storage_blocks: &'a [Block],
    progress: bool,
}

/// The name of the block that something is in, and the index of the block if it is only known when
/// the shader runs. The name is the one of the first block then.
#[doc(alias = "interface_field_name")]
fn block_name(ir: &Ir, var: VarId, value: &Rvalue) -> (String, Option<Rvalue>) {
    let var = &ir[var];
    let base = var.interface_type().map_or("", |ty| ty.name);
    if !(var.is_interface_instance() && var.ty.is_array()) {
        return (base.to_owned(), None);
    }
    let mut instance = value;
    let mut part = value;
    loop {
        part = match part {
            Rvalue::Field(f) => {
                instance = &f.record;
                instance
            }
            Rvalue::Swizzle(s) => {
                instance = &s.value;
                instance
            }
            Rvalue::Index(i) => &i.array,
            _ => break,
        };
    }
    let mut suffix = String::new();
    let mut nonconst: Option<Rvalue> = None;
    while let Rvalue::Index(i) = instance {
        let number = if let Some(index) = i.index.as_constant() {
            index.to_u32(0) as i32
        } else {
            let mut index = (*i.index).clone();
            if index.ty() != Type::UINT {
                index = i2u(index);
            }
            if i.array.ty().is_array_of_arrays() {
                index = mul(index, i.ty.arrays_of_arrays_size());
            }
            nonconst = Some(match nonconst.take() {
                Some(outer) => add(outer, index),
                None => index,
            });
            0
        };
        suffix = format!("[{number}]{suffix}");
        instance = &i.array;
    }
    (format!("{base}{suffix}"), nonconst)
}

/// A place in a block.
struct Location {
    /// The binding of the block.
    block: Rvalue,
    place: Place,
    packing: Packing,
    /// How the shader declares the memory, for the operations that need it.
    #[doc(alias = "ssbo_access_params")]
    access: u32,
}

impl BlockReferences<'_> {
    #[doc(alias = "setup_for_load_or_store")]
    fn locate(&self, ir: &Ir, var: VarId, value: &Rvalue) -> Location {
        let (name, index) = block_name(ir, var, value);
        let var = &ir[var];
        let blocks = if var.is_in_shader_storage_block() {
            self.storage_blocks
        } else {
            self.uniform_blocks
        };
        let block = blocks.iter().find(|block| block.name == name);
        let binding = Rvalue::from(block.map_or(0, |block| block.binding));
        let const_offset = if var.is_interface_instance() {
            0
        } else {
            block
                .and_then(|block| block.members.get(var.data.location as usize))
                .map_or(0, |member| member.offset)
        };
        let packing = var
            .interface_type()
            .map_or(Packing::Std140, |ty| ty.internal_ifc_packing(false));
        let place = Place::new(ir, value, const_offset, packing);
        let (coherent, restrict, volatile) = match place.member {
            Some(member) if var.is_interface_instance() => (
                member.memory_coherent,
                member.memory_restrict,
                member.memory_volatile,
            ),
            _ => (
                var.data.memory_coherent,
                var.data.memory_restrict,
                var.data.memory_volatile,
            ),
        };
        Location {
            block: match index {
                Some(index) => add(index, binding),
                None => binding,
            },
            place,
            packing,
            access: u32::from(coherent) | u32::from(restrict) << 1 | u32::from(volatile) << 2,
        }
    }

    /// The number of elements of an array without a size at the end of a storage block.
    #[doc(alias = "process_ssbo_unsized_array_length")]
    fn unsized_array_length(&self, ir: &Ir, value: &Rvalue) -> Option<Rvalue> {
        let expr = value
            .as_expr()
            .filter(|e| e.op == Op::SsboUnsizedArrayLength)?;
        let array = &expr.operands[0];
        if !array.ty().is_unsized_array() || !array.is_dereference() {
            return None;
        }
        let var = array.variable_referenced()?;
        if !ir[var].is_in_shader_storage_block() {
            return None;
        }
        let Location {
            block,
            place,
            packing,
            ..
        } = self.locate(ir, var, array);
        let element = match array {
            Rvalue::Var(_) => ir[var].ty.element()?,
            Rvalue::Field(f) => f.record.ty().members().last()?.ty.element()?,
            _ => return None,
        };
        let stride = array_stride(element, is_row_major(ir, array), packing);
        let buffer_size = Rvalue::expr(Op::GetBufferSize, Type::INT, vec![ir.copy_value(&block)]);
        let offset = u2i(add(place.offset, place.const_offset));
        let size = i2u(max2(sub(buffer_size, offset), 0));
        Some(div(size, stride))
    }

    #[doc(alias = "check_for_buffer_array_copy")]
    #[doc(alias = "check_for_buffer_struct_copy")]
    fn split_copy(ir: &mut Ir, node: NodeId, copy: &Assign) -> bool {
        let (lhs, rhs) = (&copy.lhs, &copy.rhs);
        let is_buffer = |var: VarId| {
            ir[var].is_in_buffer_block() || ir[var].data.mode == uam_ir::VarMode::ShaderShared
        };
        if !rhs.variable_referenced().is_some_and(is_buffer)
            || !rhs.is_dereference()
            || !lhs.is_dereference()
        {
            return false;
        }
        let (left, right) = (lhs.ty(), rhs.ty());
        if left.is_array() && right.is_array() {
            for i in 0..left.length {
                if ir.is_too_large() {
                    break;
                }
                let [lhs, rhs] = [lhs, rhs].map(|v| Rvalue::index(ir.copy_value(v), i));
                let part = ir.new_copy(assign(lhs, rhs));
                ir.insert_after(node, part);
            }
        } else if left.is_record() && right.is_record() {
            for member in left.members() {
                let [lhs, rhs] = [lhs, rhs].map(|v| Rvalue::field(ir.copy_value(v), member.name));
                let part = ir.new_copy(assign(lhs, rhs));
                ir.insert_after(node, part);
            }
        } else {
            return false;
        }
        ir.remove(node);
        true
    }

    /// Writes to a temporary and stores that behind the assignment.
    #[doc(alias = "check_for_ssbo_store")]
    fn store(&mut self, ir: &mut Ir, node: NodeId, store: &mut Assign) {
        if ir.is_too_large() || !store.lhs.is_dereference() {
            return;
        }
        let Some(var) = store.lhs.variable_referenced() else {
            return;
        };
        if !ir[var].is_in_shader_storage_block() {
            return;
        }
        let Location {
            block,
            place,
            packing,
            access,
        } = self.locate(ir, var, &store.lhs);
        let ty = store.lhs.ty();
        let (value, base) = temporaries(&mut Emitter::before(ir, node), ty, place.offset);
        store.lhs = value.into();
        let mut insert = |ir: &mut Ir, part: Access| {
            let (value, mask) = match part.channel {
                Some(channel) => (Rvalue::swizzle(part.value, [channel, 0, 0, 0], 1), 1),
                None => (part.value, part.mask),
            };
            let parameters = [
                (Type::UINT, "block_ref"),
                (Type::UINT, "offset"),
                (value.ty(), "value"),
                (Type::UINT, "write_mask"),
                (Type::UINT, "access"),
            ];
            let name = "__intrinsic_store_ssbo";
            let callee = intrinsic(ir, name, Type::VOID, &parameters, Intrinsic::SsboStore);
            let block = ir.copy_value(&block);
            let call = ir.new_copy(Inst::Call(Call {
                callee,
                return_deref: None,
                args: vec![block, part.offset, value, mask.into(), access.into()],
                sub_var: None,
            }));
            ir.insert_after(node, call);
        };
        Accesses {
            base,
            row_major: place.row_major,
            packing,
            is_write: true,
            insert: &mut insert,
        }
        .emit(
            ir,
            &value.into(),
            place.const_offset,
            place.matrix,
            store.write_mask,
        );
        self.progress = true;
    }

    #[doc(alias = "lower_ssbo_atomic_intrinsic")]
    fn atomic(&self, ir: &mut Ir, call: &Call) -> Option<Inst> {
        let var = call.args.first()?.variable_referenced()?;
        if !ir[var].is_in_shader_storage_block() || !is_generic_atomic(ir, call) {
            return None;
        }
        let location = self.locate(ir, var, &call.args[0]);
        let offset = add(location.place.offset, location.place.const_offset);
        let memory = Memory {
            load: Intrinsic::SsboLoad,
            suffix: "ssbo",
        };
        let block = ir.copy_value(&location.block);
        Some(atomic_call(ir, call, &memory, vec![block, offset]))
    }
}

/// Loads a scalar or a vector of a storage block to a new temporary.
#[doc(alias = "ssbo_load")]
fn load_storage(
    to: &mut Emitter<'_>,
    ty: Type,
    block: Rvalue,
    offset: Rvalue,
    access: u32,
) -> Rvalue {
    let parameters = [
        (Type::UINT, "block_ref"),
        (Type::UINT, "offset_ref"),
        (Type::UINT, "access"),
    ];
    let name = "__intrinsic_load_ssbo";
    let callee = intrinsic(to.ir, name, ty, &parameters, Intrinsic::SsboLoad);
    let result = to.temp(ty);
    to.emit(Inst::Call(Call {
        callee,
        return_deref: Some(result.into()),
        args: vec![block, offset, access.into()],
        sub_var: None,
    }));
    result.into()
}

impl VisitorMut for BlockReferences<'_> {
    const REPLACE: Replace = Replace::Enter;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if ir.is_too_large() || !value.is_dereference() {
            return;
        }
        let Some(var) = value.variable_referenced() else {
            return;
        };
        if !ir[var].is_in_buffer_block() {
            return;
        }
        let is_storage = ir[var].is_in_shader_storage_block();
        let Location {
            block,
            place,
            packing,
            access,
        } = self.locate(ir, var, value);
        let mut to = Emitter::before(ir, at.node);
        let (loaded, base) = temporaries(&mut to, value.ty(), place.offset);
        let mut insert = |ir: &mut Ir, part: Access| {
            let block = ir.copy_value(&block);
            let mut to = Emitter::before(ir, at.node);
            let value = if is_storage {
                load_storage(&mut to, part.ty, block, part.offset, access)
            } else {
                Rvalue::expr(Op::UboLoad, part.ty, vec![block, part.offset])
            };
            to.set_masked(part.value, value, part.mask);
        };
        Accesses {
            base,
            row_major: place.row_major,
            packing,
            is_write: false,
            insert: &mut insert,
        }
        .emit(ir, &loaded.into(), place.const_offset, place.matrix, 0);
        *value = loaded.into();
        self.progress = true;
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Assign(a) => {
                if Self::split_copy(ir, node, a) {
                    self.progress = true;
                    return Flow::Skip;
                }
                if let Some(length) = self.unsized_array_length(ir, &a.rhs) {
                    a.rhs = length;
                }
                self.store(ir, node, a);
            }
            Inst::Call(call) => {
                if let Some(atomic) = self.atomic(ir, call) {
                    let atomic = ir.new_node(atomic);
                    ir.replace_with(node, atomic);
                    self.progress = true;
                    return Flow::Skip;
                }
            }
            _ => {}
        }
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        match value {
            Rvalue::Expr(e) if e.op != Op::SsboUnsizedArrayLength => {
                for operand in &mut e.operands {
                    if let Some(length) = self.unsized_array_length(ir, operand) {
                        *operand = length;
                    }
                }
            }
            Rvalue::Texture(t) if matches!(t.sampler, Rvalue::Field(_)) => {
                self.replace(ir, &mut t.sampler, at);
                return Flow::Skip;
            }
            _ => {}
        }
        replace_in_value(self, ir, value, at);
        Flow::Continue
    }
}
