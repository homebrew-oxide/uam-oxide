// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain
// Copyright (C) 2018-2020 fincs

//! Builds the program from the list of instructions.

use uam_ir::StageInfo;
use uam_link::{Program, Slots};
use uam_tgsi::{
    Builder, DstReg, File as TgsiFile, Image, ImmediateType, Input, Interp, Interpolate, Mapping,
    Memory, MemoryType, Opcode, Output, Params, Property, SamplerView, Semantic, Shader, SrcReg,
    Target, Texture, TextureOffset, mask,
};
use uam_types::slots::{frag_result, system_value, varying_slot};
use uam_types::{BaseType, DepthLayout, InterpMode, Stage};

use crate::inst::{Instruction, has_resource};
use crate::params::ParameterKind;
use crate::reg::{Dst, File, Src};
use crate::visit::{Code, InOut};
use crate::{Error, shrink};

const GL_LINES: i32 = 0x1;
const GL_CCW: i32 = 0x901;
const GL_ISOLINES: i32 = 0x8e7a;

const MAX_SAMPLERS: usize = 32;
const MAX_CONSTANT_BUFFERS: u32 = 32;
/// An index of TGSI has 16 bits with a sign.
const MAX_TEMPORARIES: usize = 1 << 15;

const RESOURCE_ADDRESS: usize = 2;

pub fn translate(code: &mut Code, linked: &Program) -> Result<Shader, Error> {
    let stage = linked.stage;
    let mut slots = Slots::of_shader(&linked.ir, stage);
    shrink::inputs(&mut slots, &mut code.inputs);
    shrink::outputs(&mut slots, &mut code.outputs);
    let mapping = match stage {
        Stage::Vertex => Mapping::vertex(
            slots.inputs_read,
            slots.dual_slot_inputs,
            slots.outputs_written,
        ),
        Stage::Fragment => Mapping::fragment(
            slots.inputs_read,
            slots.outputs_written,
            slots.secondary_outputs_written,
        ),
        _ => Mapping::generic(
            slots.inputs_read,
            slots.patch_inputs_read,
            slots.outputs_written,
            slots.patch_outputs_written,
        ),
    };
    let by_register =
        |registers: &[u8], decl: &InOut| registers.get(decl.location as usize).copied();
    code.inputs
        .sort_by_key(|decl| by_register(&mapping.input_registers, decl));
    code.outputs
        .sort_by_key(|decl| by_register(&mapping.output_registers, decl));

    let temporaries = code
        .array_sizes
        .iter()
        .fold(0, |sum: usize, &size| sum.saturating_add(size as usize));
    if temporaries.saturating_add(code.registers()) > MAX_TEMPORARIES {
        return Err(Error::TooLarge);
    }

    let mut translator = Translator {
        builder: Builder::new(stage),
        stage,
        linked,
        code,
        mapping: &mapping,
        inputs: Vec::new(),
        outputs: Vec::new(),
        addresses: Vec::new(),
        system_values: Vec::new(),
        constants: Vec::new(),
        immediates: Vec::new(),
        temporaries: Vec::new(),
        arrays: Vec::new(),
    };
    translator.properties(slots.outputs_written);
    translator.declare(slots.system_values_read)?;
    for inst in &code.instructions {
        translator.instruction(inst)?;
    }
    translator.builder.instruction(Opcode::End, &[], &[], false);

    let program = translator.builder.finish().map_err(|_| Error::TooLarge)?;
    let vertex_locations = if stage == Stage::Vertex {
        mapping.vertex_locations()
    } else {
        Vec::new()
    };
    Ok(Shader {
        program,
        params: Params {
            vertex_locations,
            constants: code.params.list.iter().flat_map(|p| p.words).collect(),
            shared_size: linked.shared_size,
        },
    })
}

/// The resources that the instructions use.
struct Resources {
    samplers: [Option<SamplerView>; MAX_SAMPLERS],
    images: Vec<Option<Image>>,
    shared_memory: bool,
}

impl Resources {
    #[doc(alias = "count_resources")]
    fn new(instructions: &[Instruction], images: usize) -> Self {
        let mut resources = Self {
            samplers: [None; MAX_SAMPLERS],
            images: vec![None; images],
            shared_memory: false,
        };
        for inst in instructions {
            let (first, count) = inst.resource_range;
            let range = first as usize..first.saturating_add(count) as usize;
            if inst.op.info().is_tex {
                let samplers = &mut resources.samplers;
                let range = range.start.min(samplers.len())..range.end.min(samplers.len());
                samplers[range].fill(Some(SamplerView {
                    resource: inst.target,
                    return_types: [inst.return_type; 4],
                }));
            } else if has_resource(inst.op) || inst.op == Opcode::Store {
                match inst.resource.file {
                    File::Memory => resources.shared_memory = true,
                    File::Image => {
                        let range = range.start.min(images)..range.end.min(images);
                        resources.images[range].fill(Some(Image {
                            resource: inst.target,
                            raw: false,
                            writable: !inst.read_only,
                            format: inst.format,
                        }));
                    }
                    _ => {}
                }
            }
        }
        resources
    }
}

#[doc(alias = "st_translate")]
struct Translator<'a> {
    builder: Builder,
    stage: Stage,
    linked: &'a Program,
    code: &'a Code,
    mapping: &'a Mapping,
    /// By register. The ones that the program does not have are undefined.
    inputs: Vec<SrcReg>,
    outputs: Vec<DstReg>,
    addresses: Vec<SrcReg>,
    system_values: Vec<SrcReg>,
    constants: Vec<SrcReg>,
    immediates: Vec<SrcReg>,
    /// Temporaries are declared when an instruction uses them for the first time.
    temporaries: Vec<DstReg>,
    arrays: Vec<DstReg>,
}

impl<'a> Translator<'a> {
    fn properties(&mut self, outputs_written: u64) {
        let linked = self.linked;
        let mut set = |name, value| self.builder.property(name, value);
        if self.stage == Stage::Fragment {
            if linked.early_fragment_tests {
                set(Property::FsEarlyDepthStencil, 1);
            }
            if outputs_written & 1 << frag_result::COLOR != 0 {
                set(Property::FsColor0WritesAllCbufs, 1);
            }
            if linked.depth_layout != DepthLayout::None {
                set(Property::FsDepthLayout, linked.depth_layout as u32);
            }
        } else {
            if linked.clip_distance_array_size != 0 {
                set(
                    Property::NumClipdistEnabled,
                    linked.clip_distance_array_size,
                );
            }
            if linked.cull_distance_array_size != 0 {
                set(
                    Property::NumCulldistEnabled,
                    linked.cull_distance_array_size,
                );
            }
        }
        if linked.layer_viewport_relative {
            set(Property::LayerViewportRelative, 1);
        }
        match linked.info {
            StageInfo::None => {}
            StageInfo::TessCtrl { vertices_out } => {
                set(Property::TcsVerticesOut, vertices_out as u32);
            }
            StageInfo::TessEval {
                primitive_mode,
                spacing,
                vertex_order,
                point_mode,
            } => {
                let primitive = if primitive_mode == GL_ISOLINES {
                    GL_LINES
                } else {
                    primitive_mode
                };
                set(Property::TesPrimMode, primitive as u32);
                set(Property::TesSpacing, (spacing as u32).wrapping_add(1) % 3);
                set(Property::TesVertexOrderCw, (vertex_order != GL_CCW).into());
                set(Property::TesPointMode, (point_mode == 1).into());
            }
            StageInfo::Geometry {
                vertices_out,
                invocations,
                input_type,
                output_type,
            } => {
                set(Property::GsInputPrim, input_type as u32);
                set(Property::GsOutputPrim, output_type as u32);
                set(Property::GsMaxOutputVertices, vertices_out as u32);
                set(Property::GsInvocations, invocations as u32);
            }
            StageInfo::Compute { local_size, .. } => {
                set(Property::CsFixedBlockWidth, local_size[0]);
                set(Property::CsFixedBlockHeight, local_size[1]);
                set(Property::CsFixedBlockDepth, local_size[2]);
            }
        }
    }

    /// Declares all registers but the temporaries.
    fn declare(&mut self, system_values_read: u64) -> Result<(), Error> {
        match self.stage {
            Stage::Vertex => {
                let count = self.mapping.inputs.len() as u32;
                self.inputs = (0..count).map(|i| self.builder.vertex_input(i)).collect();
            }
            Stage::Compute => {}
            _ => self.declare_inputs()?,
        }
        match self.stage {
            Stage::Fragment => self.declare_fragment_outputs(),
            Stage::Compute => {}
            _ => self.declare_outputs()?,
        }
        if self.stage == Stage::Vertex {
            self.fill_fog();
        }
        for _ in 0..self.code.address_registers {
            self.addresses.push(self.builder.address().into());
        }
        self.system_values = vec![SrcReg::undef(); system_value::MAX as usize];
        for value in (0..u64::BITS).filter(|i| system_values_read & 1 << i != 0) {
            let semantic = system_value_semantic(value as i32);
            let semantic = semantic.ok_or(Error::Invalid("system value"))?;
            self.system_values[value as usize] = self.builder.system_value(semantic, 0);
        }
        self.declare_constants()?;
        self.declare_resources();
        Ok(())
    }

    fn declare_inputs(&mut self) -> Result<(), Error> {
        for decl in self.code.inputs.iter().filter(|decl| decl.size > 0) {
            let register = register(&self.mapping.input_registers, decl.location, "input")?;
            let input = self.mapping.inputs.get(register);
            let input = input.ok_or(Error::Invalid("input"))?;
            let interp = if self.stage == Stage::Fragment {
                Interp {
                    mode: input
                        .interpolate
                        .unwrap_or_else(|| interpolate(decl.interpolation, input.slot)),
                    location: decl.interpolate_location,
                    cylindrical_wrap: 0,
                }
            } else {
                Interp::default()
            };
            let src = self.builder.input(Input {
                semantic: input.semantic,
                semantic_index: input.semantic_index,
                interp,
                first: register as u16,
                size: decl.size as u16,
                usage_mask: usage_mask(decl),
                array_id: decl.array_id as u16,
            });
            for i in 0..decl.size as usize {
                let input = slot(&mut self.inputs, register + i);
                if input.is_undef() {
                    *input = SrcReg { array_id: 0, ..src }.offset(i as i32);
                }
            }
        }
        Ok(())
    }

    fn declare_outputs(&mut self) -> Result<(), Error> {
        for decl in self.code.outputs.iter().filter(|decl| decl.size > 0) {
            let register = register(&self.mapping.output_registers, decl.location, "output")?;
            let output = self.mapping.outputs.get(register);
            let &(semantic, semantic_index) = output.ok_or(Error::Invalid("output"))?;
            let dst = self.builder.output(Output {
                semantic,
                semantic_index,
                streams: decl.streams as u8,
                first: register as u16,
                size: decl.size as u16,
                usage_mask: usage_mask(decl),
                array_id: decl.array_id as u16,
                invariant: decl.invariant,
            });
            for i in 0..decl.size as usize {
                let output = slot(&mut self.outputs, register + i);
                if output.is_undef() {
                    *output = DstReg { array_id: 0, ..dst }.offset(i as i32);
                }
            }
        }
        Ok(())
    }

    fn declare_fragment_outputs(&mut self) {
        for &(semantic, index) in &self.mapping.outputs {
            let written = match semantic {
                Semantic::Position => mask::Z,
                Semantic::Stencil => mask::Y,
                Semantic::SampleMask => mask::X,
                _ => mask::XYZW,
            };
            let output = self.builder.next_output(semantic, index);
            self.outputs.push(output.write_mask(written));
        }
    }

    /// The fog coordinate is a scalar, but the fragment shader reads a vector.
    fn fill_fog(&mut self) {
        for (output, &(semantic, _)) in self.outputs.iter_mut().zip(&self.mapping.outputs) {
            if semantic == Semantic::Fog {
                let rest = output.write_mask(mask::XYZW & !mask::X);
                let value = self.builder.immediate_f32(&[0.0, 0.0, 0.0, 1.0]);
                self.builder
                    .instruction(Opcode::Mov, &[rest], &[value], false);
                *output = output.write_mask(mask::X);
            }
        }
    }

    fn declare_constants(&mut self) -> Result<(), Error> {
        for (i, parameter) in self.code.params.list.iter().enumerate() {
            let is_constant = parameter.kind == ParameterKind::Constant;
            let src = if is_constant && !self.code.indirect_constants {
                let ty = immediate_type(parameter.ty)?;
                self.builder.immediate(ty, &parameter.words)
            } else {
                self.builder.constant(i as u16)
            };
            self.constants.push(src);
        }
        for block in &self.linked.uniform_blocks {
            if block.binding >= MAX_CONSTANT_BUFFERS - 1 {
                return Err(Error::TooLarge);
            }
            let vectors = u16::try_from(block.size.div_ceil(16).max(1));
            let last = vectors.map_err(|_| Error::TooLarge)? - 1;
            self.builder
                .constant_range(0, last, block.binding as usize + 1);
        }
        for immediate in &self.code.immediates {
            let ty = immediate_type(immediate.ty)?;
            let src = self.builder.immediate(ty, &immediate.words);
            self.immediates.push(src);
        }
        Ok(())
    }

    fn declare_resources(&mut self) {
        let images = self.image_units();
        let resources = Resources::new(&self.code.instructions, images.len());
        for (view, &unit) in resources.samplers.iter().zip(&self.linked.sampler_units) {
            if let Some(view) = *view {
                self.builder.sampler(unit.into());
                self.builder.sampler_view(unit.into(), view);
            }
        }
        for block in &self.linked.storage_blocks {
            self.builder.buffer(block.binding as u16, false);
        }
        if resources.shared_memory {
            self.builder.memory(MemoryType::Shared);
        }
        for (image, &unit) in resources.images.iter().zip(images) {
            if let Some(image) = *image {
                self.builder.image(unit.into(), image);
            }
        }
    }

    #[doc(alias = "dst_register")]
    fn temporary(&mut self, index: i32) -> DstReg {
        let register = slot(&mut self.temporaries, index as usize);
        if register.is_undef() {
            *register = self.builder.local_temporary();
        }
        *register
    }

    fn array(&mut self, id: u32, offset: i32) -> Result<DstReg, Error> {
        let index = (id as usize).wrapping_sub(1);
        let size = self.code.array_sizes.get(index);
        let size = *size.ok_or(Error::Invalid("array"))?;
        let register = slot(&mut self.arrays, index);
        if register.is_undef() {
            *register = self.builder.array_temporary(size, true);
        }
        Ok(register.offset(offset))
    }

    fn output(&self, index: i32, array_id: u32) -> Result<DstReg, Error> {
        let (first, offset) = if array_id == 0 {
            (index as u32, 0)
        } else {
            let first = array(&self.code.outputs, array_id).ok_or(Error::Invalid("output"))?;
            (first, index - first as i32)
        };
        let register = register(&self.mapping.output_registers, first, "output")?;
        let output = self.outputs.get(register).filter(|o| !o.is_undef());
        let output = output.ok_or(Error::Invalid("output"))?;
        Ok(DstReg {
            array_id: array_id as u16,
            ..output.offset(offset)
        })
    }

    fn input(&self, src: &Src) -> Result<SrcReg, Error> {
        let registers = &self.mapping.input_registers;
        let (register, offset) = if src.array_id == 0 {
            // The index of the first register is the location. An operand can be the first one
            // although it is marked as the second, then the original reads the register behind the
            // input in front of it, or any if there is none.
            let second = src.double_reg2.then(|| src.index - 1);
            let first = second.and_then(|location| register(registers, location as u32, "").ok());
            match first {
                Some(first) => (first + 1, 0),
                // The original reads zeros behind the list.
                None if src.index as usize >= registers.len() => (0, 0),
                None => (register(registers, src.index as u32, "input")?, 0),
            }
        } else {
            let first = array(&self.code.inputs, src.array_id).ok_or(Error::Invalid("input"))?;
            (
                register(registers, first, "input")?,
                src.index - first as i32,
            )
        };
        let input = self.inputs.get(register).filter(|i| !i.is_undef());
        let input = input.ok_or(Error::Invalid("input"))?;
        Ok(SrcReg {
            array_id: src.array_id as u16,
            ..input.offset(offset)
        })
    }

    /// The addresses of all operands are in registers of their own, `register` tells which.
    #[doc(alias = "translate_addr")]
    fn address(&self, register: usize) -> Result<SrcReg, Error> {
        let address = self.addresses.get(register).copied();
        address.ok_or(Error::Invalid("address"))
    }

    #[doc(alias = "translate_dst")]
    fn dst(&mut self, dst: &Dst, saturate: bool) -> Result<DstReg, Error> {
        let mut register = match dst.file {
            File::Undefined => return Ok(DstReg::undef()),
            File::Temporary => self.temporary(dst.index),
            File::Array => self.array(dst.array_id, dst.index)?,
            File::Output => self.output(dst.index, dst.array_id)?,
            File::Address => self.address(dst.index as usize)?.into(),
            _ => return Err(Error::Invalid("result")),
        };
        register = register.write_mask(dst.write_mask);
        register.saturate = saturate;
        if dst.reladdr.is_some() {
            register = register.indirect(self.address(0)?);
        }
        if let Some(index) = dst.index2 {
            register = if dst.reladdr2.is_some() {
                register.dimension_indirect(self.address(1)?, index.into())
            } else {
                register.dimension(index.into())
            };
        }
        Ok(register)
    }

    #[doc(alias = "translate_src")]
    fn src(&mut self, src: &Src) -> Result<SrcReg, Error> {
        let index = src.index as usize;
        let mut register = match src.file {
            File::Undefined => self.builder.immediate_f32(&[0.0; 4]),
            File::Temporary => self.temporary(src.index).into(),
            File::Array => self.array(src.array_id, src.index)?.into(),
            // Blending in a shader without outputs, where the original shifts by -1.
            File::Output if self.outputs.is_empty() => {
                SrcReg::new(TgsiFile::Null, 0).swizzle([0, 0, 1, 2])
            }
            File::Output => {
                let dst = self.output(src.index, src.array_id)?;
                let first = dst.reg.write_mask.trailing_zeros() as u8;
                SrcReg::from(dst).swizzle([0, 1, 2, 3].map(|i| (first + i).min(3)))
            }
            File::Constant if src.index2.is_some() => SrcReg::new(TgsiFile::Constant, src.index),
            File::Constant | File::StateVar | File::Uniform => match self.constants.get(index) {
                Some(&constant) => constant,
                None => self.builder.immediate_f32(&[0.0; 4]),
            },
            File::Immediate => {
                let immediate = self.immediates.get(index).copied();
                immediate.ok_or(Error::Invalid("immediate"))?
            }
            File::Input => self.input(src)?,
            File::Address => self.address(index)?,
            File::SystemValue => {
                let value = self.system_values.get(index).filter(|v| !v.is_undef());
                *value.ok_or(Error::Invalid("system value"))?
            }
            File::Sampler | File::Image | File::Buffer | File::Memory => {
                return Err(Error::Invalid("resource"));
            }
        };
        if let Some(index) = src.index2 {
            register = if src.reladdr2.is_some() {
                register.dimension_indirect(self.address(1)?, index.into())
            } else {
                register.dimension(index.into())
            };
        }
        register = register.swizzle(src.swizzle.0.map(|c| c & 3));
        if src.abs {
            register = register.abs();
        }
        if src.negate {
            register = register.negate();
        }
        if src.reladdr.is_some() {
            register = register.indirect(self.address(0)?);
        }
        Ok(register)
    }

    /// The binding of each image.
    fn image_units(&self) -> &'a [u8] {
        let linked = self.linked;
        &linked.image_units[..linked.num_images as usize]
    }

    /// The register of a sampler, image or buffer, or the one with the handle.
    fn resource(&mut self, resource: &Src) -> Result<SrcReg, Error> {
        let index = resource.index as usize;
        let unit = |units: &[u8], name| {
            let unit = units.get(index).copied().map(i32::from);
            unit.ok_or(Error::Invalid(name))
        };
        let register = match resource.file {
            File::Sampler => {
                let unit = unit(&self.linked.sampler_units, "sampler")?;
                SrcReg::new(TgsiFile::Sampler, unit)
            }
            File::Image => {
                let unit = unit(self.image_units(), "image")?;
                SrcReg::new(TgsiFile::Image, unit)
            }
            File::Buffer => SrcReg::new(TgsiFile::Buffer, resource.index),
            File::Memory => SrcReg::new(TgsiFile::Memory, MemoryType::Shared as i32),
            _ => self.src(resource)?,
        };
        Ok(if resource.reladdr.is_some() {
            register.indirect(self.address(RESOURCE_ADDRESS)?)
        } else {
            register
        })
    }

    #[doc(alias = "translate_tex_offset")]
    fn texture_offset(&mut self, offset: &Src) -> Result<TextureOffset, Error> {
        let src = self.src(offset)?.reg;
        let [x, y, z, _] = src.swizzle;
        Ok(TextureOffset {
            file: src.file,
            index: src.index,
            swizzle: [x, y, z],
        })
    }

    #[doc(alias = "compile_tgsi_instruction")]
    fn instruction(&mut self, inst: &Instruction) -> Result<(), Error> {
        let mut dst = Vec::with_capacity(1);
        if inst.has_dst() {
            dst.push(self.dst(&inst.dst, inst.saturate)?);
        }
        let mut src = Vec::with_capacity(4);
        for operand in inst.sources() {
            src.push(self.src(operand)?);
        }
        let has_target = !matches!(inst.resource.file, File::Memory | File::Buffer);
        let memory = Memory {
            qualifier: inst.access,
            target: if has_target {
                inst.target
            } else {
                Target::Buffer
            },
            format: inst.format,
        };
        if inst.op.info().is_tex {
            src.push(self.resource(&inst.resource)?);
            let offsets = inst.offsets.iter();
            let texture = Texture {
                target: inst.target,
                return_type: inst.return_type,
                offsets: offsets
                    .map(|offset| self.texture_offset(offset))
                    .collect::<Result<_, _>>()?,
            };
            self.builder
                .texture_instruction(inst.op, &dst, &src, texture);
        } else if has_resource(inst.op) {
            src.insert(0, self.resource(&inst.resource)?);
            self.builder.memory_instruction(inst.op, &dst, &src, memory);
        } else if inst.op == Opcode::Store {
            let resource = DstReg::from(self.resource(&inst.resource)?);
            let resource = resource.write_mask(inst.dst.write_mask);
            self.builder
                .memory_instruction(inst.op, &[resource], &src, memory);
        } else {
            self.builder.instruction(inst.op, &dst, &src, inst.precise);
        }
        Ok(())
    }
}

/// The element of a list that grows when needed.
fn slot<T: Clone + Default>(list: &mut Vec<T>, index: usize) -> &mut T {
    if list.len() <= index {
        list.resize(index + 1, T::default());
    }
    &mut list[index]
}

fn register(registers: &[u8], location: u32, name: &'static str) -> Result<usize, Error> {
    let register = registers.get(location as usize).filter(|&&r| r != 0xff);
    register.map(|&r| r.into()).ok_or(Error::Invalid(name))
}

/// The first location of an array of inputs or outputs.
#[doc(alias = "find_inout_array")]
fn array(declarations: &[InOut], array_id: u32) -> Option<u32> {
    let mut declarations = declarations.iter();
    declarations
        .find(|decl| decl.array_id == array_id)
        .map(|decl| decl.location)
}

/// The components of the registers that a declaration uses.
fn usage_mask(decl: &InOut) -> u8 {
    match decl.usage_mask {
        mask if !decl.base.is_64bit() => mask,
        1 => mask::XY,
        2 => mask::Z | mask::W,
        _ => mask::XYZW,
    }
}

#[doc(alias = "st_translate_interp")]
fn interpolate(mode: InterpMode, slot: i32) -> Interpolate {
    match mode {
        InterpMode::None if matches!(slot, varying_slot::COL0 | varying_slot::COL1) => {
            Interpolate::Color
        }
        InterpMode::None | InterpMode::Smooth => Interpolate::Perspective,
        InterpMode::Flat => Interpolate::Constant,
        InterpMode::NoPerspective => Interpolate::Linear,
    }
}

#[doc(alias = "emit_immediate")]
fn immediate_type(ty: BaseType) -> Result<ImmediateType, Error> {
    Ok(match ty {
        BaseType::Float => ImmediateType::Float32,
        BaseType::Double => ImmediateType::Float64,
        BaseType::Int64 => ImmediateType::Int64,
        BaseType::Uint64 => ImmediateType::Uint64,
        BaseType::Int => ImmediateType::Int32,
        BaseType::Uint | BaseType::Bool => ImmediateType::Uint32,
        _ => return Err(Error::Invalid("constant")),
    })
}

#[doc(alias = "_mesa_sysval_to_semantic")]
fn system_value_semantic(value: i32) -> Option<Semantic> {
    Some(match value {
        system_value::VERTEX_ID => Semantic::VertexId,
        system_value::INSTANCE_ID => Semantic::InstanceId,
        system_value::VERTEX_ID_ZERO_BASE => Semantic::VertexIdNoBase,
        system_value::BASE_VERTEX => Semantic::BaseVertex,
        system_value::BASE_INSTANCE => Semantic::BaseInstance,
        system_value::DRAW_ID => Semantic::DrawId,
        system_value::INVOCATION_ID => Semantic::InvocationId,
        system_value::FRAG_COORD => Semantic::Position,
        system_value::FRONT_FACE => Semantic::Face,
        system_value::SAMPLE_ID => Semantic::SampleId,
        system_value::SAMPLE_POS => Semantic::SamplePos,
        system_value::SAMPLE_MASK_IN => Semantic::SampleMask,
        system_value::HELPER_INVOCATION => Semantic::HelperInvocation,
        system_value::TESS_COORD => Semantic::TessCoord,
        system_value::VERTICES_IN => Semantic::VerticesIn,
        system_value::PRIMITIVE_ID => Semantic::PrimId,
        system_value::TESS_LEVEL_OUTER => Semantic::TessOuter,
        system_value::TESS_LEVEL_INNER => Semantic::TessInner,
        system_value::LOCAL_INVOCATION_ID => Semantic::ThreadId,
        system_value::WORK_GROUP_ID => Semantic::BlockId,
        system_value::NUM_WORK_GROUPS => Semantic::GridSize,
        system_value::LOCAL_GROUP_SIZE => Semantic::BlockSize,
        system_value::SUBGROUP_SIZE => Semantic::SubgroupSize,
        system_value::SUBGROUP_INVOCATION => Semantic::SubgroupInvocation,
        system_value::SUBGROUP_EQ_MASK => Semantic::SubgroupEqMask,
        system_value::SUBGROUP_GE_MASK => Semantic::SubgroupGeMask,
        system_value::SUBGROUP_GT_MASK => Semantic::SubgroupGtMask,
        system_value::SUBGROUP_LE_MASK => Semantic::SubgroupLeMask,
        system_value::SUBGROUP_LT_MASK => Semantic::SubgroupLtMask,
        _ => return None,
    })
}
