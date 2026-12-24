// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::collections::{BTreeMap, BTreeSet};

use uam_nv50::{ProgInfo, Varying};
use uam_tgsi::{
    Declaration, DepthLayout, Dst, File, Instruction, Interpolate, InterpolateLoc, MemoryType,
    Opcode, Primitive, Program, Property, Semantic, Src, Target, Token, mask,
};
use uam_types::Stage;

use crate::Error;

/// A TGSI program with what the conversion needs to know about it.
#[doc(alias = "tgsi::Source")]
#[derive(Debug, Default)]
pub(crate) struct Source<'a> {
    pub insns: Vec<&'a Instruction>,
    pub immediates: Vec<[u32; 4]>,
    /// For each array of temporary registers in memory, what is added to the index of a register.
    #[doc(alias = "indirectTempOffsets")]
    pub array_offsets: BTreeMap<u16, i32>,
    /// The array of each temporary register, 0 for none.
    #[doc(alias = "tempArrayId")]
    pub temp_arrays: Vec<u16>,
    pub memory_types: Vec<MemoryType>,
    pub buffer_atomics: Vec<bool>,
    indirect_arrays: BTreeSet<u16>,
    /// The first register and the size of each array.
    arrays: BTreeMap<u16, (i32, i32)>,
}

impl<'a> Source<'a> {
    /// Reads the whole program and writes what it finds to `info`.
    #[doc(alias = "scanSource")]
    pub fn scan(program: &'a Program, info: &mut ProgInfo) -> Result<Self, Error> {
        let scan = program.scan();
        let size = |file| scan.file_size(file) as usize;
        let mut source = Self {
            temp_arrays: vec![0; size(File::Temporary)],
            memory_types: vec![MemoryType::Global; size(File::Memory)],
            buffer_atomics: vec![false; size(File::Buffer)],
            ..Self::default()
        };
        info.inputs = vec![Varying::default(); size(File::Input)];
        info.outputs = vec![Varying::default(); size(File::Output)];
        info.sys_vals = vec![Varying::default(); size(File::SystemValue)];
        match info.stage {
            Stage::Geometry => info.geometry.instance_count = 1,
            Stage::Fragment => {
                info.fragment.writes_depth = scan.writes_z;
                info.fragment.uses_discard = scan.uses_kill;
            }
            _ => {}
        }
        info.io.viewport_id = -1;
        for token in &program.tokens {
            match token {
                Token::Declaration(decl) => source.scan_declaration(decl, info),
                Token::Immediate(imm) => source.immediates.push(imm.words),
                Token::Instruction(insn) => {
                    source.insns.push(insn);
                    source.scan_instruction(insn, info)?;
                }
                &Token::Property(property, value) => scan_property(property, value, info),
            }
        }
        info.num_immediates = scan.num_immediates as u16;

        let mut base = 0;
        for id in &source.indirect_arrays {
            let (first, size) = source.arrays.get(id).copied().unwrap_or_default();
            source.array_offsets.insert(*id, base - first);
            base += size;
        }
        info.bin.tls_space += base as u32 * 16;
        info.assign_slots();
        Ok(source)
    }

    fn scan_declaration(&mut self, decl: &Declaration, info: &mut ProgInfo) {
        let range = usize::from(decl.range.0)..usize::from(decl.range.1) + 1;
        let (name, first_index) = decl
            .semantic
            .map_or((Semantic::Generic, 0), |s| (s.name, s.index));
        let semantics = range.clone().zip(first_index..);
        match decl.file {
            File::Input if info.stage == Stage::Vertex => {
                for i in range {
                    info.inputs[i].semantic = Semantic::Generic;
                    info.inputs[i].semantic_index = i as u8;
                }
            }
            File::Input => {
                for (i, index) in semantics {
                    let input = &mut info.inputs[i];
                    input.id = i as u8;
                    input.semantic = name;
                    input.semantic_index = index as u8;
                    if info.stage == Stage::Fragment {
                        let interp = decl.interp.unwrap_or_default();
                        match interp.mode {
                            Interpolate::Constant => input.flat = true,
                            Interpolate::Color => input.sc = true,
                            Interpolate::Linear => input.linear = true,
                            Interpolate::Perspective => {}
                        }
                        input.centroid |= interp.location != InterpolateLoc::Center;
                    }
                    if name == Semantic::Patch {
                        input.patch = true;
                        add_patch_constant(info, index);
                    }
                }
            }
            File::Output => {
                for (i, index) in semantics {
                    scan_output(info, i, name, index);
                }
            }
            File::SystemValue => {
                scan_system_value(info, decl.range.0, name);
                for (i, index) in semantics {
                    let value = &mut info.sys_vals[i];
                    value.semantic = name;
                    value.semantic_index = index as u8;
                    value.input = matches!(name, Semantic::InstanceId | Semantic::VertexId)
                        || name == Semantic::PrimId && info.stage == Stage::Fragment;
                    value.patch |= matches!(name, Semantic::TessOuter | Semantic::TessInner);
                }
            }
            File::Memory => self.memory_types[range].fill(decl.memory_type),
            File::Temporary => {
                let id = decl.array_id.unwrap_or(0);
                let (first, size) = (range.start as i32, range.len() as i32);
                self.temp_arrays[range].fill(id);
                if id != 0 {
                    self.arrays.entry(id).or_insert((first, size));
                }
            }
            File::Buffer => self.buffer_atomics[range].fill(decl.atomic),
            _ => {}
        }
    }

    fn scan_instruction(&mut self, insn: &Instruction, info: &mut ProgInfo) -> Result<(), Error> {
        match insn.opcode {
            Opcode::Barrier => info.num_barriers = 1,
            Opcode::Fbfetch => info.fragment.reads_framebuffer = true,
            Opcode::InterpSample => info.fragment.reads_sample_locations = true,
            _ => {}
        }
        let is_global = |file, index: i16| {
            let ty = self.memory_types.get(index as usize);
            file != File::Memory || ty == Some(&MemoryType::Global)
        };
        if let Some(dst) = insn.dst.first() {
            match dst.file {
                File::Output => scan_result(dst, info),
                File::Temporary => {
                    if let Some(indirect) = dst.indirect {
                        self.indirect_arrays.insert(indirect.array_id);
                    }
                }
                File::Buffer | File::Image | File::Memory if is_global(dst.file, dst.index) => {
                    info.io.global_access |= 2;
                }
                _ => {}
            }
            if insn.opcode == Opcode::Store && dst.file != File::Memory {
                info.io.global_access |= 2;
                if dst.file == File::Input
                    && let Some(input) = varying_mut(info, dst.file, dst.index)
                {
                    input.mask |= 1;
                }
            }
        }
        if let Some(src) = insn.src.first()
            && is_global(src.file, src.index)
        {
            info.io.global_access |= match insn.opcode {
                Opcode::Load => 1,
                opcode if crate::tables::atomic_op(opcode).is_some() => 2,
                _ => 0,
            };
        }
        for (s, src) in insn.src.iter().enumerate() {
            self.scan_operand(src, crate::tables::src_mask(insn, s), info);
        }
        if let Some(texture) = &insn.texture {
            for offset in &texture.offsets {
                let src = crate::tables::offset_src(offset);
                self.scan_operand(&src, offset_mask(texture.target), info);
            }
        }
        Ok(())
    }

    #[doc(alias = "scanInstructionSrc")]
    fn scan_operand(&mut self, src: &Src, used: u8, info: &mut ProgInfo) {
        match src.file {
            File::Temporary => {
                if let Some(indirect) = src.indirect {
                    self.indirect_arrays.insert(indirect.array_id);
                }
            }
            File::Output if src.indirect.is_some() => {
                info.outputs
                    .iter_mut()
                    .for_each(|output| output.oread = true);
            }
            File::Output => {
                if let Some(output) = varying_mut(info, src.file, src.index) {
                    output.oread = true;
                }
            }
            File::SystemValue => {
                if varying(info, src.file, src.index).semantic == Semantic::SamplePos {
                    info.fragment.reads_sample_locations = true;
                }
            }
            File::Input if src.indirect.is_some() => {
                info.inputs
                    .iter_mut()
                    .for_each(|input| input.mask = mask::XYZW);
            }
            File::Input => {
                let Some(input) = varying_mut(info, src.file, src.index) else {
                    return;
                };
                for (c, swizzle) in src.swizzle.iter().enumerate() {
                    if used & 1 << c != 0 {
                        input.mask |= 1 << swizzle;
                    }
                }
                match input.semantic {
                    Semantic::PSize | Semantic::PrimId | Semantic::Fog => input.mask &= mask::X,
                    Semantic::PCoord => input.mask &= mask::XY,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The list with a register and its place there. A constant index can be outside of what is
/// declared. The original has 80 system values, 80 inputs and 80 outputs behind each other, so
/// that such an index can meet the next list.
fn place(file: File, index: i16) -> Option<(File, usize)> {
    let first = match file {
        File::SystemValue => 0,
        File::Input => 80,
        _ => 160,
    };
    let place = usize::try_from(first + i32::from(index)).ok()?;
    let lists = [File::SystemValue, File::Input, File::Output];
    Some((*lists.get(place / 80)?, place % 80))
}

/// The varying of a register. One that is not declared has the first slot.
pub(crate) fn varying(info: &ProgInfo, file: File, index: i16) -> Varying {
    let declared = place(file, index).and_then(|(file, i)| match file {
        File::SystemValue => info.sys_vals.get(i),
        File::Input => info.inputs.get(i),
        _ => info.outputs.get(i),
    });
    declared.copied().unwrap_or(Varying {
        mask: mask::XYZW,
        ..Varying::default()
    })
}

fn varying_mut(info: &mut ProgInfo, file: File, index: i16) -> Option<&mut Varying> {
    let (file, i) = place(file, index)?;
    match file {
        File::SystemValue => info.sys_vals.get_mut(i),
        File::Input => info.inputs.get_mut(i),
        _ => info.outputs.get_mut(i),
    }
}

fn add_patch_constant(info: &mut ProgInfo, index: u16) {
    info.num_patch_constants = u16::from(info.num_patch_constants).max(index + 1) as u8;
}

fn scan_output(info: &mut ProgInfo, i: usize, name: Semantic, index: u16) {
    let fragment = info.stage == Stage::Fragment;
    match name {
        Semantic::Position if fragment => info.io.frag_depth = i as u8,
        Semantic::Color if fragment => info.fragment.num_colour_results += 1,
        Semantic::ClipDist => info.io.gen_user_clip = -1,
        Semantic::SampleMask => info.io.sample_mask = i as u8,
        Semantic::ViewportIndex => info.io.viewport_id = i as i8,
        Semantic::Patch => add_patch_constant(info, index),
        _ => {}
    }
    let output = &mut info.outputs[i];
    output.patch |= matches!(
        name,
        Semantic::Patch | Semantic::TessOuter | Semantic::TessInner
    );
    output.id = i as u8;
    output.semantic = name;
    output.semantic_index = index as u8;
}

fn scan_system_value(info: &mut ProgInfo, first: u16, name: Semantic) {
    match name {
        Semantic::InstanceId => info.io.instance_id = first as u8,
        Semantic::VertexId => info.io.vertex_id = first as u8,
        Semantic::BaseVertex | Semantic::BaseInstance | Semantic::DrawId => {
            info.vertex.uses_draw_parameters = true;
        }
        Semantic::SampleId | Semantic::SamplePos => info.fragment.persample_invocation = true,
        Semantic::SampleMask => info.fragment.uses_sample_mask_in = true,
        _ => {}
    }
}

/// Notes which components of an output an instruction writes.
fn scan_result(dst: &Dst, info: &mut ProgInfo) {
    if dst.indirect.is_some() {
        info.outputs
            .iter_mut()
            .for_each(|output| output.mask = mask::XYZW);
    }
    let Some(output) = varying_mut(info, dst.file, dst.index) else {
        return;
    };
    output.mask |= dst.write_mask;
    if matches!(
        output.semantic,
        Semantic::PSize
            | Semantic::PrimId
            | Semantic::Layer
            | Semantic::ViewportIndex
            | Semantic::ViewportMask
            | Semantic::Fog
    ) {
        output.mask &= mask::X;
    }
}

fn scan_property(property: Property, value: u32, info: &mut ProgInfo) {
    match property {
        Property::GsOutputPrim => info.geometry.output_prim = Primitive::from_number(value),
        Property::GsInputPrim => info.geometry.input_prim = Primitive::from_number(value),
        Property::GsMaxOutputVertices => info.geometry.max_vertices = value,
        Property::GsInvocations => info.geometry.instance_count = value,
        Property::FsColor0WritesAllCbufs => info.fragment.separate_frag_data = true,
        Property::FsDepthLayout => {
            info.fragment.has_zcull_test_mask = true;
            info.fragment.zcull_test_mask = match DepthLayout::from_number(value) {
                Some(DepthLayout::Greater) => 0x10,
                Some(DepthLayout::Less) => 0x01,
                Some(DepthLayout::Unchanged) => 0x00,
                _ => 0x11,
            };
        }
        Property::TcsVerticesOut => info.tess.output_patch_size = value as u8,
        Property::TesPrimMode => info.tess.domain = Primitive::from_number(value),
        Property::TesSpacing => info.tess.partitioning = value as u8,
        Property::TesVertexOrderCw => info.tess.winding = value as i8,
        Property::TesPointMode => {
            info.tess.output_prim = Some(if value != 0 {
                Primitive::Points
            } else {
                Primitive::Triangles
            });
        }
        Property::CsFixedBlockWidth => info.compute.num_threads[0] = value as u16,
        Property::CsFixedBlockHeight => info.compute.num_threads[1] = value as u16,
        Property::CsFixedBlockDepth => info.compute.num_threads[2] = value as u16,
        Property::NumClipdistEnabled => info.io.clip_distances = value as u8,
        Property::NumCulldistEnabled => info.io.cull_distances = value as u8,
        Property::FsEarlyDepthStencil => info.fragment.early_frag_tests = value != 0,
        Property::LayerViewportRelative => info.io.layer_viewport_relative = value != 0,
        _ => {}
    }
}

/// The components of an offset that the target uses.
#[doc(alias = "texOffsetMask")]
fn offset_mask(target: Target) -> u8 {
    match target {
        Target::Buffer
        | Target::D1
        | Target::Shadow1D
        | Target::D1Array
        | Target::Shadow1DArray => mask::X,
        Target::D3 => mask::XYZ,
        _ => mask::XY,
    }
}
