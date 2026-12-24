// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

//! Walks over the IR and makes a list of instructions.

mod dereference;
mod emit;
mod expression;
mod intrinsic;
mod statement;
mod texture;

use std::collections::HashMap;

use uam_ir::{Ir, Rvalue, VarId};
use uam_tgsi::InterpolateLoc;
use uam_types::{BaseType, InterpMode, Stage, Type};

use crate::inst::Instruction;
use crate::limits::MAX_DEPTH;
use crate::params::Parameters;
use crate::reg::{File, Src};
use crate::{Error, Linked};

/// The registers that a variable stands in.
#[doc(alias = "variable_storage")]
#[derive(Clone, Copy, Debug)]
struct Storage {
    file: File,
    index: i32,
    component: u8,
    array_id: u32,
}

/// An input or output that the program declares.
#[doc(alias = "inout_decl")]
#[derive(Clone, Debug)]
pub struct InOut {
    /// A number of [`uam_types::slots`].
    pub location: u32,
    /// 0 if it is not accessed as an array.
    pub array_id: u32,
    pub size: u32,
    pub interpolate_location: InterpolateLoc,
    pub interpolation: InterpMode,
    /// Two bits for the vertex stream of each component.
    pub streams: u32,
    pub base: BaseType,
    pub usage_mask: u8,
    pub invariant: bool,
}

/// A constant of the program, up to four words.
#[doc(alias = "immediate_storage")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Immediate {
    pub ty: BaseType,
    pub words: Vec<u32>,
}

/// The list of instructions and what belongs to it.
#[derive(Clone, Debug, Default)]
pub struct Code {
    pub instructions: Vec<Instruction>,
    pub immediates: Vec<Immediate>,
    pub params: Parameters,
    pub inputs: Vec<InOut>,
    pub outputs: Vec<InOut>,
    pub next_temp: u32,
    /// The number of registers of each array of temporaries. The number of an array starts at 1.
    pub array_sizes: Vec<u32>,
    pub address_registers: usize,
    /// Some access to the constants has an address that is not known.
    pub indirect_constants: bool,
}

#[doc(alias = "glsl_to_tgsi_visitor")]
pub struct Visitor<'a> {
    ir: &'a Ir,
    stage: Stage,
    linked: &'a Linked,
    code: Code,
    variables: HashMap<VarId, Storage>,
    input_arrays: u32,
    output_arrays: u32,
    precise: bool,
    /// Constants go to the parameters inside of the constant for an array.
    in_array: bool,
    /// The last instruction, if the expression that was visited last emitted it.
    own_tail: Option<usize>,
    depth: u32,
}

impl<'a> Visitor<'a> {
    fn new(ir: &'a Ir, stage: Stage, linked: &'a Linked, params: Parameters) -> Self {
        Self {
            ir,
            stage,
            linked,
            code: Code {
                params,
                next_temp: 1,
                ..Code::default()
            },
            variables: HashMap::new(),
            input_arrays: 0,
            output_arrays: 0,
            precise: false,
            in_array: false,
            own_tail: None,
            depth: 0,
        }
    }

    /// Emits what is needed to get a value and returns where it is.
    fn value(&mut self, value: &Rvalue) -> Result<Src, Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        let src = match value {
            Rvalue::Error => return Err(Error::Invalid("value")),
            Rvalue::Constant(constant) => self.constant(constant)?,
            Rvalue::Var(deref) => self.variable(value, deref.var)?,
            Rvalue::Index(index) => self.index(value, index)?,
            Rvalue::Field(field) => self.field(value, field)?,
            Rvalue::Expr(expr) => self.expression(expr)?,
            Rvalue::Swizzle(swizzle) => {
                let src = self.value(&swizzle.value)?;
                let mask = swizzle.mask.used();
                let last = mask.len().max(1) - 1;
                let components = [0, 1, 2, 3].map(|i: usize| {
                    let component = mask.get(i.min(last)).copied().unwrap_or(0);
                    src.swizzle.get(usize::from(component & 3))
                });
                src.swizzled(crate::reg::Swizzle(components))
            }
            Rvalue::Texture(texture) => self.texture(texture)?,
        };
        self.depth -= 1;
        Ok(src)
    }
}

/// Translates the top level list of a shader.
pub fn visit(ir: &Ir, stage: Stage, linked: &Linked, params: Parameters) -> Result<Code, Error> {
    let mut visitor = Visitor::new(ir, stage, linked, params);
    visitor.list(ir.body)?;
    Ok(visitor.code)
}

/// The registers that a value takes.
fn type_size(ty: Type) -> u32 {
    ty.count_attribute_slots(false)
}

/// Like [`type_size`], but samplers and images take a register only if they are bindless.
#[doc(alias = "st_glsl_storage_type_size")]
fn storage_size(ty: Type, bindless: bool) -> u32 {
    if let Some(element) = ty.element() {
        storage_size(element, bindless).wrapping_mul(ty.length)
    } else if ty.is_record() {
        ty.members()
            .iter()
            .fold(0, |n: u32, m| n.wrapping_add(storage_size(m.ty, bindless)))
    } else if ty.is_sampler() || ty.is_image() {
        bindless.into()
    } else {
        type_size(ty)
    }
}
