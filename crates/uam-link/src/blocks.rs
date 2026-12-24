// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

//! Finds the uniform blocks and storage blocks that a shader uses and lays out their members.

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, Visitor, VisitorMut, visit_list, visit_list_mut};
use uam_ir::{Block, BlockMember, Ir, Rvalue, VarId, VarMode};
use uam_types::context::MAX_SHADER_STORAGE_BLOCK_SIZE;
use uam_types::{Packing, Type};

use crate::Log;
use crate::order::table_order;
use crate::resource::{Part, PartCounter, ResourceVisitor, visit_type};

/// More elements than this in an array of blocks are an error here. The limit for all blocks of a
/// shader is far below it.
const MAX_ELEMENTS: u32 = 1 << 20;

fn all_elements(length: u32) -> Vec<u32> {
    (0..length.min(MAX_ELEMENTS + 1)).collect()
}

#[doc(alias = "glsl_align")]
fn align(offset: u32, alignment: u32) -> u32 {
    offset.wrapping_add(alignment.wrapping_sub(1)) & !alignment.wrapping_sub(1)
}

/// Gives each member its offset in the buffer.
#[doc(alias = "ubo_visitor")]
struct Members<'a> {
    log: &'a mut Log,
    offset: u32,
    size: u32,
    members: Vec<BlockMember>,
}

impl Members<'_> {
    fn align_record(&mut self, ty: Type, row_major: bool, packing: Packing) {
        let alignment = if packing == Packing::Std430 {
            ty.std430_base_alignment(row_major)
        } else {
            ty.std140_base_alignment(row_major)
        };
        self.offset = align(self.offset, alignment);
    }
}

impl ResourceVisitor for Members<'_> {
    fn enter_record(&mut self, ty: Type, row_major: bool, packing: Packing) {
        self.align_record(ty, row_major, packing);
    }

    fn leave_record(&mut self, ty: Type, row_major: bool, packing: Packing) {
        self.align_record(ty, row_major, packing);
    }

    fn set_buffer_offset(&mut self, offset: u32) {
        self.offset = offset;
    }

    fn part(&mut self, part: Part) {
        let row_major = part.row_major && part.ty.without_array().is_matrix();
        let mut sized = part.ty;
        if part.ty.is_unsized_array() {
            if !part.last {
                self.log.error(&format!(
                    "unsized array `{}' definition: only last member of a shader storage block \
                     can be defined as unsized array",
                    part.name
                ));
            }
            sized = part.ty.without_array();
        }
        let (alignment, size) = if part.packing == Packing::Std430 {
            (
                part.ty.std430_base_alignment(row_major),
                sized.std430_size(row_major),
            )
        } else {
            (
                part.ty.std140_base_alignment(row_major),
                sized.std140_size(row_major),
            )
        };
        self.offset = align(self.offset, alignment);
        self.members.push(BlockMember {
            name: part.name.to_owned(),
            offset: self.offset,
        });
        self.offset = self.offset.wrapping_add(size);
        self.size = align(self.offset, 16);
    }
}

/// A block that the shader uses.
#[doc(alias = "link_uniform_block_active")]
struct Active {
    name: &'static str,
    ty: Type,
    has_instance_name: bool,
    is_storage: bool,
    binding: Option<u32>,
    /// The used elements of each dimension if it is an array.
    #[doc(alias = "uniform_block_array_elements")]
    used: Vec<Vec<u32>>,
    /// A variable whose array shrinks to the used elements.
    shrinks: Option<VarId>,
}

#[doc(alias = "link_uniform_block_active_visitor")]
struct ActiveBlocks<'a> {
    log: &'a mut Log,
    blocks: Vec<Active>,
    index: HashMap<&'static str, usize>,
}

impl ActiveBlocks<'_> {
    #[doc(alias = "process_block")]
    fn block(&mut self, ir: &Ir, var: VarId) -> Option<&mut Active> {
        let var = &ir[var];
        let interface = var.interface_type()?;
        let has_instance_name = var.is_interface_instance();
        let ty = if has_instance_name { var.ty } else { interface };
        let is_storage = var.data.mode == VarMode::ShaderStorage;
        let next = self.blocks.len();
        let index = *self.index.entry(interface.name()).or_insert(next);
        if index == next {
            self.blocks.push(Active {
                name: interface.name(),
                ty,
                has_instance_name,
                is_storage,
                binding: var
                    .data
                    .explicit_binding
                    .then_some(i32::from(var.data.binding) as u32),
                used: Vec::new(),
                shrinks: None,
            });
        }
        let block = &mut self.blocks[index];
        // The original mixes up a uniform block and a storage block that are equal otherwise.
        if block.ty != ty
            || block.has_instance_name != has_instance_name
            || block.is_storage != is_storage
        {
            self.log.error(&format!(
                "uniform block `{}' has mismatching definitions",
                interface.name()
            ));
            return None;
        }
        Some(block)
    }
}

/// The variable of a chain of indexes, and the indexes from the first dimension on.
fn array_chain(value: &Rvalue) -> Option<(VarId, Vec<(&Rvalue, Type)>)> {
    let mut chain = Vec::new();
    let mut value = value;
    while let Rvalue::Index(index) = value {
        chain.push((&*index.index, index.array.ty()));
        value = &index.array;
    }
    chain.reverse();
    Some((value.as_var()?, chain))
}

impl Visitor for ActiveBlocks<'_> {
    fn variable(&mut self, ir: &Ir, var: VarId) -> Flow {
        let variable = &ir[var];
        if !variable.is_in_buffer_block() || variable.interface_packing() == Some(Packing::Packed) {
            return Flow::Continue;
        }
        let Some(block) = self.block(ir, var) else {
            return Flow::Stop;
        };
        let mut ty = block.ty;
        while let Some(element) = ty.element() {
            block.used.push(all_elements(ty.length));
            ty = element;
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        if let Some(var) = value.as_var() {
            if ir[var].is_in_buffer_block() && self.block(ir, var).is_none() {
                return Flow::Stop;
            }
            return Flow::Continue;
        }
        if !matches!(value, Rvalue::Index(_)) {
            return Flow::Continue;
        }
        let Some((var, chain)) = array_chain(value) else {
            return Flow::Continue;
        };
        if !ir[var].is_in_buffer_block() || !ir[var].is_interface_instance() {
            return Flow::Continue;
        }
        let packed = ir[var].interface_packing() == Some(Packing::Packed);
        let Some(block) = self.block(ir, var) else {
            return Flow::Stop;
        };
        if packed {
            block.shrinks = Some(var);
            for (i, (index, array)) in chain.into_iter().enumerate() {
                if block.used.len() == i {
                    block.used.push(Vec::new());
                }
                let used = &mut block.used[i];
                if let Some(index) = index.as_constant() {
                    if !used.contains(&index.to_u32(0)) {
                        used.push(index.to_u32(0));
                    }
                } else if (used.len() as u32) < array.length {
                    *used = all_elements(array.length);
                }
            }
        }
        Flow::Skip
    }
}

/// Changes the types in the first access to each array of blocks. The other ones keep the type.
struct Shrink(HashMap<VarId, Type>);

impl VisitorMut for Shrink {
    fn enter_value(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        let Some((var, chain)) = array_chain(value).filter(|(_, chain)| !chain.is_empty()) else {
            return Flow::Continue;
        };
        let Some(mut ty) = self.0.remove(&var) else {
            return Flow::Continue;
        };
        let mut types = Vec::new();
        for _ in chain {
            types.push(ty);
            ty = ty.element().unwrap_or(ty);
        }
        let mut value = value;
        while let Rvalue::Index(index) = value {
            value = &mut index.array;
            let Some(ty) = types.pop() else { break };
            match value {
                Rvalue::Index(index) => index.ty = ty,
                Rvalue::Var(deref) => deref.ty = ty,
                _ => {}
            }
        }
        Flow::Continue
    }
}

#[doc(alias = "resize_block_array")]
fn shrunk(ty: Type, used: &[Vec<u32>]) -> Type {
    match (ty.element(), used) {
        (Some(element), [first, rest @ ..]) => {
            Type::array(shrunk(element, rest), first.len() as u32)
        }
        _ => ty,
    }
}

/// The uniform blocks and the storage blocks of a shader.
pub(crate) fn link_uniform_blocks(ir: &mut Ir, log: &mut Log) -> [Vec<Block>; 2] {
    let mut active = ActiveBlocks {
        log,
        blocks: Vec::new(),
        index: HashMap::new(),
    };
    visit_list(&mut active, ir, ir.body);
    let mut blocks = active.blocks;

    let mut shrink = Shrink(HashMap::new());
    for block in &mut blocks {
        if let Some(var) = block.shrinks {
            block.ty = shrunk(block.ty, &block.used);
            ir[var].ty = block.ty;
            shrink.0.insert(var, block.ty);
        }
    }
    if !shrink.0.is_empty() {
        visit_list_mut(&mut shrink, ir, ir.body);
    }

    let mut counter = PartCounter::default();
    let mut parts = 0;
    let names: Vec<_> = blocks.iter().map(|block| block.name).collect();
    let mut result = [Vec::new(), Vec::new()];
    let order = table_order(&names);
    for (list, is_storage) in result.iter_mut().zip([false, true]) {
        for block in order.iter().map(|&i| &blocks[i]) {
            if block.is_storage != is_storage {
                continue;
            }
            let elements = block.used.iter().map(|used| used.len() as u64);
            let count = elements.fold(1, u64::saturating_mul);
            parts = count
                .saturating_mul(counter.count(block.ty.without_array()).max(1))
                .saturating_add(parts);
            if count > MAX_ELEMENTS.into() || parts > PartCounter::MAX {
                log.error(&format!("block `{}' is too large\n", block.name));
                return result;
            }
            let mut binding = 0;
            for_elements(&block.used, block.name.to_owned(), &mut |name| {
                list.push(create_block(block, name, binding, log));
                binding += 1;
            });
        }
    }
    result
}

/// Calls `f` with the name of each element of an array with these used indexes.
#[doc(alias = "process_block_array")]
fn for_elements(used: &[Vec<u32>], name: String, f: &mut impl FnMut(String)) {
    if let [first, rest @ ..] = used {
        for i in first {
            for_elements(rest, format!("{name}[{i}]"), f);
        }
    } else {
        f(name);
    }
}

#[doc(alias = "process_block_array_leaf")]
fn create_block(block: &Active, name: String, offset: u32, log: &mut Log) -> Block {
    let ty = block.ty;
    if block.binding.is_none() {
        log.error(&format!("block `{}' has no binding\n", ty.name()));
    }
    let mut members = Members {
        log,
        offset: 0,
        size: 0,
        members: Vec::new(),
    };
    let prefix = if block.has_instance_name { &name } else { "" };
    visit_type(&mut members, ty.without_array(), prefix);
    let Members { size, members, .. } = members;
    if block.is_storage && size > MAX_SHADER_STORAGE_BLOCK_SIZE {
        log.error(&format!(
            "shader storage block `{}' has size {}, which is larger than the maximum allowed \
             ({MAX_SHADER_STORAGE_BLOCK_SIZE})",
            ty.name(),
            size as i32
        ));
    }
    Block {
        name,
        members,
        binding: block.binding.map_or(0, |b| b.wrapping_add(offset)),
        size,
    }
}
