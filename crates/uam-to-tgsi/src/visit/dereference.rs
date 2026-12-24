// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_ir::{Field, Index, Rvalue, VarId, VarMode, Variable};
use uam_tgsi::{InterpolateLoc, Opcode, mask};
use uam_types::slots::frag_result;
use uam_types::{BaseType, Stage, Type};

use super::emit::RESOURCE_ADDRESS;
use super::{InOut, Storage, Visitor, storage_size, type_size};
use crate::Error;
use crate::inst::texture_target;
use crate::reg::{Dst, File, Src, Swizzle};

/// Marks a `stream` that has two bits for each component.
const PACKED_STREAMS: u32 = 1 << 31;

/// The sampler or image that an expression stands for.
pub(super) struct Binding {
    pub index: i32,
    /// Is added to `index`.
    pub address: Option<Src>,
    /// The first one that it can be and their number.
    pub range: (u32, u32),
}

impl Visitor<'_> {
    pub(super) fn variable(&mut self, value: &Rvalue, id: VarId) -> Result<Src, Error> {
        if let Some(handle) = self.bound_handle(value)? {
            return Ok(handle);
        }
        let ir = self.ir;
        let var = &ir[id];
        let storage = match self.variables.get(&id) {
            Some(&storage) => storage,
            None => {
                let storage = self.add_storage(id, var)?;
                self.variables.insert(id, storage);
                storage
            }
        };
        let mut src = Src::with_type(
            storage.file,
            storage.index,
            var.ty,
            storage.component,
            storage.array_id,
        );
        src.is_double_vertex_input = self.stage == Stage::Vertex
            && var.data.mode == VarMode::ShaderIn
            && var.ty.without_array().is_double();
        Ok(src)
    }

    fn add_storage(&mut self, id: VarId, var: &Variable) -> Result<Storage, Error> {
        let simple = |file, index| Storage {
            file,
            index,
            component: 0,
            array_id: 0,
        };
        match var.data.mode {
            VarMode::Uniform => {
                // A member of a block whose access was not lowered has no parameter. The original
                // reads the first one then.
                let index = self.code.params.uniforms.get(&id);
                Ok(simple(File::Uniform, index.copied().unwrap_or(0)))
            }
            VarMode::SystemValue => Ok(simple(File::SystemValue, var.data.location)),
            VarMode::ShaderIn => {
                let mut decl = self.declaration(var)?;
                if self.is_inout_array(var) {
                    self.input_arrays += 1;
                    decl.array_id = self.input_arrays;
                }
                let storage = Storage {
                    component: component(var),
                    array_id: decl.array_id,
                    ..simple(File::Input, decl.location as i32)
                };
                self.code.inputs.push(decl);
                Ok(storage)
            }
            VarMode::ShaderOut => {
                let mut decl = self.declaration(var)?;
                decl.location += frag_result::MAX as u32 * u32::from(var.data.index);
                if self.is_inout_array(var) {
                    self.output_arrays += 1;
                    decl.array_id = self.output_arrays;
                }
                let storage = Storage {
                    component: component(var),
                    array_id: decl.array_id,
                    ..simple(File::Output, decl.location as i32)
                };
                self.code.outputs.push(decl);
                if !var.data.fb_fetch_output {
                    return Ok(storage);
                }
                let Storage {
                    file,
                    index,
                    component,
                    array_id,
                } = storage;
                let output = Src::with_type(file, index, var.ty, component, array_id);
                let temp = self.temporary(var.ty)?;
                self.emit(Opcode::Fbfetch, Dst::from(temp.clone()), [output])?;
                Ok(Storage {
                    file: temp.file,
                    index: temp.index,
                    component,
                    array_id: temp.array_id,
                })
            }
            VarMode::Auto | VarMode::Temporary => {
                let src = self.temporary(var.ty)?;
                Ok(Storage {
                    array_id: src.array_id,
                    ..simple(src.file, src.index)
                })
            }
            _ => Err(Error::Unsupported(format!(
                "Failed to make storage for {}\n",
                var.name()
            ))),
        }
    }

    /// An input or output that is not an array.
    fn declaration(&self, var: &Variable) -> Result<InOut, Error> {
        let location = u32::try_from(var.data.location);
        let ty = var.ty.without_array();
        let components = match ty.vector_elements {
            0 => 4,
            n => u32::from(n),
        };
        let first = component(var);
        let stream = var.data.stream;
        let streams = if stream & PACKED_STREAMS != 0 {
            stream & !PACKED_STREAMS
        } else {
            (0..components).fold(0, |all, i| {
                all | (stream & 3) << (2 * (u32::from(first) + i))
            })
        };
        let register_type = match var.ty.element() {
            Some(element) if self.is_per_vertex(var) => element,
            _ => var.ty,
        };
        Ok(InOut {
            location: location.map_err(|_| Error::Invalid("location"))?,
            array_id: 0,
            size: type_size(register_type),
            interpolate_location: if var.data.centroid {
                InterpolateLoc::Centroid
            } else if var.data.sample {
                InterpolateLoc::Sample
            } else {
                InterpolateLoc::Center
            },
            interpolation: var.data.interpolation,
            streams,
            base: ty.base,
            usage_mask: (((1u32 << components) - 1) << first) as u8,
            invariant: var.data.invariant,
        })
    }

    /// Whether the outer array has one element for each vertex.
    fn is_per_vertex(&self, var: &Variable) -> bool {
        let input = var.data.mode == VarMode::ShaderIn;
        let stage = match self.stage {
            Stage::Geometry | Stage::TessEval => input,
            Stage::TessCtrl => true,
            _ => false,
        };
        stage && !var.data.patch
    }

    /// Whether the variable is declared as an array of registers.
    fn is_inout_array(&self, var: &Variable) -> bool {
        match (self.stage, var.data.mode) {
            (Stage::Vertex, VarMode::ShaderIn) | (Stage::Fragment, VarMode::ShaderOut) => false,
            _ if self.is_per_vertex(var) => {
                let element = var.ty.element();
                element.is_some_and(|ty| ty.is_array() || ty.is_matrix())
            }
            _ => var.ty.is_array() || var.ty.is_matrix(),
        }
    }

    pub(super) fn index(&mut self, value: &Rvalue, index: &Index) -> Result<Src, Error> {
        if let Some(handle) = self.bound_handle(value)? {
            return Ok(handle);
        }
        let ir = self.ir;
        let var = value.variable_referenced().map(|var| &ir[var]);
        let mut size = if index.ty.without_array().is_record() {
            storage_size(index.ty, var.is_some_and(|v| v.data.bindless))
        } else {
            type_size(index.ty)
        };
        let known = index.index.evaluate(ir);
        let mut src = self.value(&index.array)?;

        let patch = var.is_some_and(|v| v.data.patch);
        let is_2d = src.index2.is_none()
            && match self.stage {
                Stage::TessCtrl => matches!(src.file, File::Input | File::Output) && !patch,
                Stage::TessEval => src.file == File::Input && !patch,
                Stage::Geometry => src.file == File::Input,
                _ => false,
            };
        if is_2d {
            size = 1;
        }
        if let Some(known) = known {
            if self.stage == Stage::Vertex && src.file == File::Input {
                size = index.ty.count_attribute_slots(true);
            }
            if is_2d {
                src.index2 = Some(known.i32(0) as i16);
            } else {
                let offset = known.i32(0).wrapping_mul(size as i32);
                src.index = src.index.wrapping_add(offset);
            }
        } else {
            let mut address = self.value(&index.index)?;
            if size != 1 {
                let scaled = self.temporary(Type::INT)?;
                let size = self.int(size as i32)?;
                self.emit(Opcode::Mul, scaled.clone().into(), [address, size])?;
                address = scaled;
            }
            if is_2d {
                src.index2 = Some(0);
                src.reladdr2 = Some(Box::new(address));
            } else {
                if let Some(outer) = src.reladdr.take() {
                    let sum = self.temporary(Type::INT)?;
                    self.emit(Opcode::Add, sum.clone().into(), [address, *outer])?;
                    address = sum;
                }
                src.reladdr = Some(Box::new(address));
            }
        }
        src.ty = index.ty.base;
        Ok(src)
    }

    pub(super) fn field(&mut self, value: &Rvalue, field: &Field) -> Result<Src, Error> {
        if let Some(handle) = self.bound_handle(value)? {
            return Ok(handle);
        }
        let mut src = self.value(&field.record)?;
        let var = value.variable_referenced();
        let bindless = var.is_some_and(|var| self.ir[var].data.bindless);
        let members = field.record.ty().members();
        let before = members.get(..field.field).ok_or(Error::Invalid("member"))?;
        let offset = before.iter().fold(0i32, |n, member| {
            n.wrapping_add(storage_size(member.ty, bindless) as i32)
        });
        src.swizzle = if field.ty.is_scalar() || field.ty.is_vector() {
            Swizzle::for_size(field.ty.vector_elements.into())
        } else {
            Swizzle::XYZW
        };
        src.index = src.index.wrapping_add(offset);
        src.ty = field.ty.base;
        Ok(src)
    }

    /// The handle of a sampler or image that is bound to a unit. `None` if the value is something
    /// else.
    #[doc(alias = "handle_bound_deref")]
    fn bound_handle(&mut self, value: &Rvalue) -> Result<Option<Src>, Error> {
        let ty = value.ty();
        if !ty.is_image() && !ty.is_sampler() {
            return Ok(None);
        }
        let Some(var) = value.variable_referenced() else {
            return Ok(None);
        };
        let data = &self.ir[var].data;
        if data.mode != VarMode::Uniform || data.bindless {
            return Ok(None);
        }
        let (file, op) = if ty.is_image() {
            (File::Image, Opcode::Img2hnd)
        } else {
            (File::Sampler, Opcode::Samp2hnd)
        };
        let binding = self.binding(value, true)?;
        let resource = self.resource(file, &binding)?;
        let handle = self.temporary(Type::UVEC2)?;
        let dst = Dst::from(handle.clone()).masked(mask::XY);
        let index = self.emit(op, dst, [])?;
        let inst = &mut self.code.instructions[index];
        inst.target = texture_target(ty, false);
        inst.resource = resource;
        inst.resource_range = binding.range;
        Ok(Some(handle))
    }

    /// The register for a binding, with the address loaded.
    pub(super) fn resource(&mut self, file: File, binding: &Binding) -> Result<Src, Error> {
        let mut resource = Src::new(file, binding.index, BaseType::Uint);
        if let Some(address) = &binding.address {
            self.emit_address(RESOURCE_ADDRESS, address.clone())?;
            resource.reladdr = Some(Box::new(address.clone()));
        }
        Ok(resource)
    }

    /// Finds the sampler or image. `opaque` is false for handles, where only the place in the
    /// variable counts.
    #[doc(alias = "get_deref_offsets")]
    pub(super) fn binding(&mut self, value: &Rvalue, opaque: bool) -> Result<Binding, Error> {
        let invalid = Error::Invalid("sampler or image");
        let var = value.variable_referenced().ok_or(invalid.clone())?;
        let mut offsets = Offsets {
            elements: 1,
            index: 0,
            address: None,
            location: self.ir[var].data.location as u32,
        };
        self.add_offsets(value, &mut offsets)?;
        let (mut base, mut size) = (0, offsets.elements);
        if offsets.address.is_none() {
            (base, size) = (offsets.index.into(), 1);
        }
        let mut index = offsets.index;
        if opaque {
            let uniform = self.linked.uniforms.get(offsets.location as usize);
            let first = uniform.and_then(|u| u.opaque_index).ok_or(invalid)?;
            base += u32::from(first);
            index = index.wrapping_add(first.into());
        }
        Ok(Binding {
            index: index.into(),
            address: offsets.address,
            range: (base, size),
        })
    }

    #[doc(alias = "calc_deref_offsets")]
    fn add_offsets(&mut self, value: &Rvalue, offsets: &mut Offsets) -> Result<(), Error> {
        match value {
            Rvalue::Field(field) => {
                self.add_offsets(&field.record, offsets)?;
                let before = field.record.ty().record_location_offset(field.field as u32);
                offsets.location = offsets.location.wrapping_add(before);
                Ok(())
            }
            Rvalue::Index(index) => {
                if let Some(known) = index.index.evaluate(self.ir) {
                    let offset = known.u32(0).wrapping_mul(offsets.elements);
                    offsets.index = offsets.index.wrapping_add(offset as u16);
                } else {
                    let temp = self.temporary(Type::UINT)?;
                    let dst = Dst::from(temp.clone()).masked(mask::X);
                    let address = self.value(&index.index)?;
                    if offsets.elements != 1 {
                        let elements = self.int(offsets.elements as i32)?;
                        self.emit(Opcode::Mul, dst, [address, elements])?;
                    } else {
                        self.emit(Opcode::Mov, dst, [address])?;
                    }
                    if let Some(sum) = &offsets.address {
                        let dst = Dst::from(sum.clone()).masked(mask::X);
                        self.emit(Opcode::Add, dst, [sum.clone(), temp])?;
                    } else {
                        offsets.address = Some(temp);
                    }
                }
                let length = index.array.ty().length;
                offsets.elements = offsets.elements.wrapping_mul(length);
                self.add_offsets(&index.array, offsets)
            }
            _ => Ok(()),
        }
    }
}

struct Offsets {
    /// The number of samplers or images in what was looked at so far.
    elements: u32,
    index: u16,
    address: Option<Src>,
    location: u32,
}

/// The first component of the location that the variable uses, in numbers of its type.
fn component(var: &Variable) -> u8 {
    let component = var.data.location_frac & 3;
    if var.ty.without_array().is_64bit() {
        component / 2
    } else {
        component
    }
}
