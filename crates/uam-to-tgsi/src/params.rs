// SPDX-License-Identifier: MIT
// Copyright (C) 1999-2008  Brian Paul   All Rights Reserved.
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation

//! What the program expects in the constant buffer of the driver.

use std::collections::HashMap;

use uam_ir::{Constant, Declared, Inst, Ir, VarId, VarMode};
use uam_types::{BaseType, Type};

use crate::Error;
use crate::limits::MAX_PARAMETERS;
use crate::reg::Swizzle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterKind {
    State,
    Constant,
    Uniform,
}

#[doc(alias = "gl_program_parameter")]
#[derive(Clone, Debug)]
pub struct Parameter {
    pub kind: ParameterKind,
    /// How many of the words are used.
    size: usize,
    pub ty: BaseType,
    pub words: [u32; 4],
    state: [i16; 5],
}

/// A uniform that stands in the constant buffer of the driver, where the application cannot reach
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverUniform {
    pub name: String,
    pub parameter: usize,
}

#[doc(alias = "gl_program_parameter_list")]
#[derive(Clone, Debug, Default)]
pub struct Parameters {
    pub list: Vec<Parameter>,
    /// The first parameter of each uniform.
    pub uniforms: HashMap<VarId, i32>,
    pub driver_uniforms: Vec<DriverUniform>,
}

impl Parameters {
    /// Adds parameters for all uniforms that are not in a block.
    #[doc(alias = "_mesa_generate_parameters_list_for_uniforms")]
    #[doc(alias = "_mesa_associate_uniform_storage")]
    pub fn new(ir: &Ir) -> Result<Self, Error> {
        let mut params = Self::default();
        for node in ir.iter(ir.body) {
            let Inst::Variable(id) = ir[node] else {
                continue;
            };
            let var = &ir[id];
            if var.data.mode != VarMode::Uniform
                || var.is_in_buffer_block()
                || var.name().starts_with("gl_")
            {
                continue;
            }
            let first = params.list.len();
            let mut leaves = Leaves {
                params: &mut params,
                bindless: var.data.bindless,
                hidden: var.data.how_declared == Declared::Hidden,
                name: var.name().to_owned(),
            };
            leaves.add(var.ty, var.constant_initializer.as_ref())?;
            let used = params.list.len() > first;
            let index = if used { first as i32 } else { -1 };
            params.uniforms.insert(id, index);
        }
        Ok(params)
    }

    fn push(
        &mut self,
        kind: ParameterKind,
        size: usize,
        ty: BaseType,
        words: [u32; 4],
    ) -> Result<usize, Error> {
        if self.list.len() >= MAX_PARAMETERS {
            return Err(Error::TooLarge);
        }
        self.list.push(Parameter {
            kind,
            size,
            ty,
            words,
            state: [0; 5],
        });
        Ok(self.list.len() - 1)
    }

    /// The parameter for a piece of the state of OpenGL.
    #[doc(alias = "_mesa_add_state_reference")]
    pub fn state(&mut self, tokens: [i16; 5]) -> Result<usize, Error> {
        if let Some(index) = self.list.iter().position(|p| p.state == tokens) {
            return Ok(index);
        }
        let index = self.push(ParameterKind::State, 4, BaseType::Error, [0; 4])?;
        self.list[index].state = tokens;
        Ok(index)
    }

    /// A parameter with these words, and where they are in it.
    #[doc(alias = "_mesa_add_typed_unnamed_constant")]
    pub fn constant(&mut self, words: &[u32], ty: BaseType) -> Result<(usize, Swizzle), Error> {
        if let Some(found) = self.find_constant(words) {
            return Ok(found);
        }
        if let [word] = *words {
            let free = |p: &Parameter| p.kind == ParameterKind::Constant && p.size < 4;
            if let Some(index) = self.list.iter().position(free) {
                let parameter = &mut self.list[index];
                let component = parameter.size;
                parameter.words[component] = word;
                parameter.size += 1;
                return Ok((index, Swizzle::splat(component as u8)));
            }
        }
        let mut padded = [0; 4];
        padded[..words.len()].copy_from_slice(words);
        let index = self.push(ParameterKind::Constant, words.len(), ty, padded)?;
        let swizzle = if words.len() == 1 {
            Swizzle::X
        } else {
            Swizzle::XYZW
        };
        Ok((index, swizzle))
    }

    #[doc(alias = "lookup_parameter_constant")]
    fn find_constant(&self, words: &[u32]) -> Option<(usize, Swizzle)> {
        let constants = self.list.iter().enumerate();
        constants
            .filter(|(_, p)| p.kind == ParameterKind::Constant && words.len() <= p.size)
            .find_map(|(index, p)| {
                let mut swizzle = [0; 4];
                for (i, word) in words.iter().enumerate() {
                    let same_place = words.len() > 1 && p.words[i] == *word;
                    swizzle[i] = if same_place {
                        i as u8
                    } else {
                        p.words[..p.size].iter().position(|w| w == word)? as u8
                    };
                }
                let last = swizzle[words.len() - 1];
                swizzle[words.len()..].fill(last);
                Some((index, Swizzle(swizzle)))
            })
    }
}

/// Walks over the parts of a uniform that have a location of their own.
#[doc(alias = "program_resource_visitor")]
#[doc(alias = "add_uniform_to_shader")]
struct Leaves<'a> {
    params: &'a mut Parameters,
    bindless: bool,
    hidden: bool,
    name: String,
}

impl Leaves<'_> {
    fn add(&mut self, ty: Type, value: Option<&Constant>) -> Result<(), Error> {
        let length = self.name.len();
        let element = |i: usize| value.and_then(|v| v.elements.get(i));
        if ty.is_record() || ty.is_interface() {
            for (i, member) in ty.members().iter().enumerate() {
                self.name.push('.');
                self.name.push_str(member.name);
                self.add(member.ty, element(i))?;
                self.name.truncate(length);
            }
            return Ok(());
        }
        if let Some(inner) = ty.element()
            && (inner.is_array() || inner.is_record() || inner.is_interface())
        {
            for i in 0..ty.length.max(1) as usize {
                self.name.push_str(&format!("[{i}]"));
                self.add(inner, element(i))?;
                self.name.truncate(length);
            }
            return Ok(());
        }
        self.visit_field(ty, value)
    }

    fn visit_field(&mut self, ty: Type, value: Option<&Constant>) -> Result<(), Error> {
        if ty.contains_opaque() && !self.bindless {
            return Ok(());
        }
        let first = self.params.list.len();
        for i in 0..ty.arrays_of_arrays_size().max(1) as usize {
            let element = if ty.is_array() {
                value.and_then(|v| v.elements.get(i))
            } else {
                value
            };
            self.add_vectors(ty.without_array(), element)?;
        }
        if !self.hidden {
            self.params.driver_uniforms.push(DriverUniform {
                name: self.name.clone(),
                parameter: first,
            });
        }
        Ok(())
    }

    /// Adds one parameter for each column, two if it does not fit into one.
    fn add_vectors(&mut self, ty: Type, value: Option<&Constant>) -> Result<(), Error> {
        let rows = usize::from(ty.vector_elements);
        for column in 0..usize::from(ty.matrix_columns) {
            let mut words = [0; 8];
            for row in 0..rows {
                let Some(value) = value else { break };
                let bits = value.values[column * rows + row];
                match ty.base {
                    BaseType::Bool => words[row] = if bits != 0 { !0 } else { 0 },
                    _ if ty.is_64bit() => {
                        words[2 * row] = bits as u32;
                        words[2 * row + 1] = (bits >> 32) as u32;
                    }
                    _ => words[row] = bits as u32,
                }
            }
            let (vectors, _) = words.as_chunks::<4>();
            for &vector in &vectors[..if ty.is_dual_slot() { 2 } else { 1 }] {
                self.params
                    .push(ParameterKind::Uniform, 4, ty.base, vector)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_share_parameters() {
        let mut params = Parameters::default();
        let mut add = |words: &[u32]| params.constant(words, BaseType::Uint).unwrap();
        assert_eq!(add(&[1, 2]), (0, Swizzle::XYZW));
        assert_eq!(add(&[2]), (0, Swizzle::Y));
        assert_eq!(add(&[3]), (0, Swizzle::Z));
        assert_eq!(add(&[2, 3]), (0, Swizzle([1, 2, 2, 2])));
        assert_eq!(add(&[1, 2, 3, 4]), (1, Swizzle::XYZW));
        assert_eq!(params.list[0].words, [1, 2, 3, 0]);
    }

    #[test]
    fn uniforms() {
        let mut ir = Ir::default();
        let ty = Type::array(Type::MAT2, 2);
        let var = ir.new_var(ty, "m", VarMode::Uniform);
        let block = ir.new_var(Type::VEC4, "gl_state", VarMode::Uniform);
        ir.declare(ir.body, block);
        ir.declare(ir.body, var);
        let params = Parameters::new(&ir).unwrap();
        assert_eq!(params.list.len(), 4);
        assert_eq!(params.uniforms[&var], 0);
        assert_eq!(params.driver_uniforms[0].name, "m");
    }
}
