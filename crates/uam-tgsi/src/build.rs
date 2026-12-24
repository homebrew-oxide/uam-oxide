// SPDX-License-Identifier: MIT
// Copyright 2009-2010 VMware, Inc.

use std::fmt;

use uam_types::Stage;

use crate::{
    Declaration, Dimension, Dst, File, Image, Immediate, ImmediateType, Indirect, Instruction,
    Interp, Memory, MemoryType, Opcode, Program, Property, SamplerView, Semantic, SemanticIndex,
    Src, Texture, Token, mask,
};

const MAX_INPUTS: usize = 320;
const MAX_OUTPUTS: usize = 320;
const MAX_SYSTEM_VALUES: usize = 32;
const MAX_VERTEX_INPUTS: u32 = 32;
const MAX_IMMEDIATES: usize = 4096;
const MAX_CONSTANT_BUFFERS: usize = 32;
const MAX_CONSTANT_RANGES: usize = 32;
const MAX_ARRAY_TEMPS: usize = 256;
const MAX_ADDRESSES: u16 = 3;
const MAX_SAMPLERS: usize = 32;
const MAX_SAMPLER_VIEWS: usize = 128;
const MAX_IMAGES: usize = 32;
const MAX_BUFFERS: usize = 32;

/// An operand for [`Builder`].
#[doc(alias = "ureg_src")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SrcReg {
    /// The builder fills in the array of [`Src::indirect`].
    pub reg: Src,
    pub array_id: u16,
}

impl SrcReg {
    #[doc(alias = "ureg_src_register")]
    pub fn new(file: File, index: i32) -> Self {
        Self::in_array(file, index, 0)
    }

    #[doc(alias = "ureg_src_array_register")]
    pub fn in_array(file: File, index: i32, array_id: u16) -> Self {
        let reg = Src {
            file,
            index: index as i16,
            swizzle: [0, 1, 2, 3],
            ..Src::default()
        };
        Self { reg, array_id }
    }

    #[doc(alias = "ureg_src_undef")]
    pub fn undef() -> Self {
        Self::default()
    }

    #[doc(alias = "ureg_src_is_undef")]
    pub fn is_undef(&self) -> bool {
        self.reg.file == File::Null
    }

    #[doc(alias = "ureg_negate")]
    pub fn negate(mut self) -> Self {
        self.reg.negate = !self.reg.negate;
        self
    }

    #[doc(alias = "ureg_abs")]
    pub fn abs(mut self) -> Self {
        self.reg.absolute = true;
        self.reg.negate = false;
        self
    }

    /// Picks components from the ones that the operand has already picked.
    #[doc(alias = "ureg_swizzle")]
    pub fn swizzle(mut self, components: [u8; 4]) -> Self {
        self.reg.swizzle = components.map(|c| self.reg.swizzle[usize::from(c)]);
        self
    }

    #[doc(alias = "ureg_scalar")]
    pub fn scalar(self, component: u8) -> Self {
        self.swizzle([component; 4])
    }

    #[doc(alias = "ureg_src_indirect")]
    pub fn indirect(mut self, address: Self) -> Self {
        self.reg.indirect = Some(address.as_indirect());
        self
    }

    #[doc(alias = "ureg_src_dimension")]
    pub fn dimension(mut self, index: i32) -> Self {
        self.reg.dimension = Some(dimension(index, None));
        self
    }

    #[doc(alias = "ureg_src_dimension_indirect")]
    pub fn dimension_indirect(mut self, address: Self, index: i32) -> Self {
        self.reg.dimension = Some(dimension(index, Some(address)));
        self
    }

    #[doc(alias = "ureg_src_array_offset")]
    pub fn offset(mut self, offset: i32) -> Self {
        self.reg.index = self.reg.index.wrapping_add(offset as i16);
        self
    }

    fn as_indirect(&self) -> Indirect {
        Indirect {
            file: self.reg.file,
            index: self.reg.index,
            swizzle: self.reg.swizzle[0],
            array_id: 0,
        }
    }

    fn finish(self) -> Src {
        let array_id = indirect_array(self.reg.file, self.array_id);
        Src {
            indirect: self.reg.indirect.map(|i| Indirect { array_id, ..i }),
            dimension: self.reg.dimension.map(|d| in_array(d, array_id)),
            ..self.reg
        }
    }
}

/// Reads all components of the register.
impl From<DstReg> for SrcReg {
    fn from(dst: DstReg) -> Self {
        let reg = Src {
            file: dst.reg.file,
            index: dst.reg.index,
            swizzle: [0, 1, 2, 3],
            absolute: false,
            negate: false,
            indirect: dst.reg.indirect,
            dimension: dst.reg.dimension,
        };
        Self {
            reg,
            array_id: dst.array_id,
        }
    }
}

/// The place for a result, for [`Builder`].
#[doc(alias = "ureg_dst")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DstReg {
    /// The builder fills in the array of [`Dst::indirect`].
    pub reg: Dst,
    pub array_id: u16,
    pub saturate: bool,
}

impl DstReg {
    #[doc(alias = "ureg_dst_register")]
    pub fn new(file: File, index: i32) -> Self {
        Self::in_array(file, index, 0)
    }

    #[doc(alias = "ureg_dst_array_register")]
    pub fn in_array(file: File, index: i32, array_id: u16) -> Self {
        let reg = Dst {
            file,
            index: index as i16,
            write_mask: mask::XYZW,
            ..Dst::default()
        };
        Self {
            reg,
            array_id,
            saturate: false,
        }
    }

    #[doc(alias = "ureg_dst_undef")]
    pub fn undef() -> Self {
        Self::default()
    }

    #[doc(alias = "ureg_dst_is_undef")]
    pub fn is_undef(&self) -> bool {
        self.reg.file == File::Null
    }

    #[doc(alias = "ureg_writemask")]
    pub fn write_mask(mut self, mask: u8) -> Self {
        self.reg.write_mask &= mask;
        self
    }

    #[doc(alias = "ureg_saturate")]
    pub fn saturate(mut self) -> Self {
        self.saturate = true;
        self
    }

    #[doc(alias = "ureg_dst_indirect")]
    pub fn indirect(mut self, address: SrcReg) -> Self {
        self.reg.indirect = Some(address.as_indirect());
        self
    }

    #[doc(alias = "ureg_dst_dimension")]
    pub fn dimension(mut self, index: i32) -> Self {
        self.reg.dimension = Some(dimension(index, None));
        self
    }

    #[doc(alias = "ureg_dst_dimension_indirect")]
    pub fn dimension_indirect(mut self, address: SrcReg, index: i32) -> Self {
        self.reg.dimension = Some(dimension(index, Some(address)));
        self
    }

    #[doc(alias = "ureg_dst_array_offset")]
    pub fn offset(mut self, offset: i32) -> Self {
        self.reg.index = self.reg.index.wrapping_add(offset as i16);
        self
    }

    fn finish(self) -> Dst {
        let array_id = indirect_array(self.reg.file, self.array_id);
        Dst {
            indirect: self.reg.indirect.map(|i| Indirect { array_id, ..i }),
            dimension: self.reg.dimension.map(|d| in_array(d, array_id)),
            ..self.reg
        }
    }
}

/// Writes all components of the register.
impl From<SrcReg> for DstReg {
    fn from(src: SrcReg) -> Self {
        let reg = Dst {
            file: src.reg.file,
            index: src.reg.index,
            write_mask: mask::XYZW,
            indirect: src.reg.indirect,
            dimension: src.reg.dimension,
        };
        Self {
            reg,
            array_id: src.array_id,
            saturate: false,
        }
    }
}

fn dimension(index: i32, address: Option<SrcReg>) -> Dimension {
    Dimension {
        index: index as i16,
        indirect: address.map(|a| a.as_indirect()),
    }
}

fn in_array(dimension: Dimension, array_id: u16) -> Dimension {
    Dimension {
        indirect: dimension.indirect.map(|i| Indirect { array_id, ..i }),
        ..dimension
    }
}

/// Inputs and outputs are declared one by one, so an access to them never names an array.
fn indirect_array(file: File, array_id: u16) -> u16 {
    match file {
        File::Input | File::Output => 0,
        _ => array_id,
    }
}

/// An input of any stage but the vertex shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub semantic: Semantic,
    pub semantic_index: u16,
    /// Only fragment shaders declare it.
    pub interp: Interp,
    pub first: u16,
    /// The number of registers.
    pub size: u16,
    pub usage_mask: u8,
    pub array_id: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub semantic: Semantic,
    pub semantic_index: u16,
    /// The vertex stream of each component, two bits each.
    pub streams: u8,
    pub first: u16,
    /// The number of registers.
    pub size: u16,
    pub usage_mask: u8,
    pub array_id: u16,
    pub invariant: bool,
}

#[derive(Debug)]
struct TempRange {
    first: u32,
    local: bool,
    is_array: bool,
    array_id: Option<u16>,
}

#[derive(Debug)]
struct PartialImmediate {
    value: Immediate,
    used: usize,
}

/// More registers of one kind than TGSI can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyRegisters;

impl fmt::Display for TooManyRegisters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("too many immediates, inputs or outputs")
    }
}

impl std::error::Error for TooManyRegisters {}

/// Builds a [`Program`]. Registers can be declared at any time, [`finish`](Self::finish) puts the
/// declarations in front of the instructions.
#[doc(alias = "ureg_program")]
#[derive(Debug)]
pub struct Builder {
    stage: Stage,
    properties: [Option<u32>; Property::ALL.len()],
    vertex_inputs: u64,
    inputs: Vec<Input>,
    system_values: Vec<(Semantic, u16)>,
    outputs: Vec<Output>,
    samplers: Vec<u16>,
    sampler_views: Vec<(u16, SamplerView)>,
    images: Vec<(u16, Image)>,
    buffers: Vec<(u16, bool)>,
    memories: [bool; MemoryType::ALL.len()],
    constants: Vec<Vec<(u16, u16)>>,
    temps: Vec<TempRange>,
    num_temps: u32,
    num_array_temps: usize,
    num_addresses: u16,
    immediates: Vec<PartialImmediate>,
    instructions: Vec<Instruction>,
    overflow: bool,
}

impl Builder {
    #[doc(alias = "ureg_create")]
    pub fn new(stage: Stage) -> Self {
        Self {
            stage,
            properties: [None; Property::ALL.len()],
            vertex_inputs: 0,
            inputs: Vec::new(),
            system_values: Vec::new(),
            outputs: Vec::new(),
            samplers: Vec::new(),
            sampler_views: Vec::new(),
            images: Vec::new(),
            buffers: Vec::new(),
            memories: [false; MemoryType::ALL.len()],
            constants: vec![Vec::new(); MAX_CONSTANT_BUFFERS],
            temps: Vec::new(),
            num_temps: 0,
            num_array_temps: 0,
            num_addresses: 0,
            immediates: Vec::new(),
            instructions: Vec::new(),
            overflow: false,
        }
    }

    #[doc(alias = "ureg_property")]
    pub fn property(&mut self, name: Property, value: u32) {
        self.properties[name as usize] = Some(value);
    }

    #[doc(alias = "ureg_DECL_fs_input_cyl_centroid_layout")]
    pub fn input(&mut self, input: Input) -> SrcReg {
        let same = |i: &&mut Input| {
            (i.semantic, i.semantic_index, i.array_id)
                == (input.semantic, input.semantic_index, input.array_id)
        };
        let first = if let Some(old) = self.inputs.iter_mut().find(same) {
            old.usage_mask |= input.usage_mask;
            old.first
        } else {
            if self.inputs.len() < MAX_INPUTS {
                self.inputs.push(input);
            } else {
                self.overflow = true;
            }
            input.first
        };
        SrcReg::in_array(File::Input, first.into(), input.array_id)
    }

    #[doc(alias = "ureg_DECL_vs_input")]
    pub fn vertex_input(&mut self, index: u32) -> SrcReg {
        self.vertex_inputs |= 1 << index;
        SrcReg::new(File::Input, index as i32)
    }

    #[doc(alias = "ureg_DECL_system_value")]
    pub fn system_value(&mut self, semantic: Semantic, semantic_index: u16) -> SrcReg {
        let value = (semantic, semantic_index);
        let index = find_or_push(&mut self.system_values, MAX_SYSTEM_VALUES, value, |v| *v);
        self.overflow |= index == MAX_SYSTEM_VALUES;
        SrcReg::new(File::SystemValue, index as i32)
    }

    #[doc(alias = "ureg_DECL_output_layout")]
    pub fn output(&mut self, output: Output) -> DstReg {
        let same = |o: &&mut Output| {
            (o.semantic, o.semantic_index, o.array_id)
                == (output.semantic, output.semantic_index, output.array_id)
        };
        let first = if let Some(old) = self.outputs.iter_mut().find(same) {
            old.usage_mask |= output.usage_mask;
            old.streams |= output.streams;
            old.first
        } else {
            if self.outputs.len() < MAX_OUTPUTS {
                self.outputs.push(output);
            } else {
                self.overflow = true;
            }
            output.first
        };
        DstReg::in_array(File::Output, first.into(), output.array_id)
    }

    /// Declares an output with all components in the next free register.
    #[doc(alias = "ureg_DECL_output")]
    pub fn next_output(&mut self, semantic: Semantic, semantic_index: u16) -> DstReg {
        let end = self.outputs.iter().map(|o| o.first + o.size).max();
        self.output(Output {
            semantic,
            semantic_index,
            streams: 0,
            first: end.unwrap_or(0),
            size: 1,
            usage_mask: mask::XYZW,
            array_id: 0,
            invariant: false,
        })
    }

    /// Declares the part of a constant buffer from `first` to `last`.
    #[doc(alias = "ureg_DECL_constant2D")]
    pub fn constant_range(&mut self, first: u16, last: u16, buffer: usize) {
        let ranges = &mut self.constants[buffer];
        if ranges.len() < MAX_CONSTANT_RANGES {
            ranges.push((first, last));
        }
    }

    /// Declares one register of the constant buffer 0.
    #[doc(alias = "ureg_DECL_constant")]
    pub fn constant(&mut self, index: u16) -> SrcReg {
        let ranges = &mut self.constants[0];
        let inside = ranges.iter().any(|&(f, l)| f <= index && l >= index);
        if !inside {
            let beside = ranges.iter_mut().find_map(|(first, last)| {
                if u32::from(*last) + 1 == index.into() {
                    Some(last)
                } else if u32::from(*first) == u32::from(index) + 1 {
                    Some(first)
                } else {
                    None
                }
            });
            if let Some(end) = beside {
                *end = index;
            } else if ranges.len() < MAX_CONSTANT_RANGES {
                ranges.push((index, index));
            } else {
                let all = ranges.iter().fold((index, index), |all, range| {
                    (all.0.min(range.0), all.1.max(range.1))
                });
                *ranges = vec![all];
            }
        }
        SrcReg::new(File::Constant, index.into()).dimension(0)
    }

    #[doc(alias = "ureg_DECL_temporary")]
    pub fn temporary(&mut self) -> DstReg {
        self.alloc_temporary(false)
    }

    #[doc(alias = "ureg_DECL_local_temporary")]
    pub fn local_temporary(&mut self) -> DstReg {
        self.alloc_temporary(true)
    }

    fn alloc_temporary(&mut self, local: bool) -> DstReg {
        let index = self.num_temps;
        self.num_temps += 1;
        let last = self.temps.last();
        if last.is_none_or(|t| t.is_array || t.local != local) {
            self.temps.push(TempRange {
                first: index,
                local,
                is_array: false,
                array_id: None,
            });
        }
        DstReg::new(File::Temporary, index as i32)
    }

    #[doc(alias = "ureg_DECL_array_temporary")]
    pub fn array_temporary(&mut self, size: u32, local: bool) -> DstReg {
        let first = self.num_temps;
        self.num_temps += size;
        let array_id = (self.num_array_temps < MAX_ARRAY_TEMPS).then(|| {
            self.num_array_temps += 1;
            self.num_array_temps as u16
        });
        self.temps.push(TempRange {
            first,
            local,
            is_array: true,
            array_id,
        });
        DstReg::in_array(File::Temporary, first as i32, array_id.unwrap_or(0))
    }

    #[doc(alias = "ureg_DECL_address")]
    pub fn address(&mut self) -> DstReg {
        if self.num_addresses == MAX_ADDRESSES {
            return DstReg::new(File::Address, 0);
        }
        self.num_addresses += 1;
        DstReg::new(File::Address, i32::from(self.num_addresses) - 1)
    }

    #[doc(alias = "ureg_DECL_sampler")]
    pub fn sampler(&mut self, index: u16) -> SrcReg {
        find_or_push(&mut self.samplers, MAX_SAMPLERS, index, |s| *s);
        SrcReg::new(File::Sampler, index.into())
    }

    #[doc(alias = "ureg_DECL_sampler_view")]
    pub fn sampler_view(&mut self, index: u16, view: SamplerView) -> SrcReg {
        find_or_push(
            &mut self.sampler_views,
            MAX_SAMPLER_VIEWS,
            (index, view),
            |v| v.0,
        );
        SrcReg::new(File::SamplerView, index.into())
    }

    #[doc(alias = "ureg_DECL_image")]
    pub fn image(&mut self, index: u16, image: Image) -> SrcReg {
        find_or_push(&mut self.images, MAX_IMAGES, (index, image), |i| i.0);
        SrcReg::new(File::Image, index.into())
    }

    #[doc(alias = "ureg_DECL_buffer")]
    pub fn buffer(&mut self, index: u16, atomic: bool) -> SrcReg {
        find_or_push(&mut self.buffers, MAX_BUFFERS, (index, atomic), |b| b.0);
        SrcReg::new(File::Buffer, index.into())
    }

    #[doc(alias = "ureg_DECL_memory")]
    pub fn memory(&mut self, memory_type: MemoryType) -> SrcReg {
        self.memories[memory_type as usize] = true;
        SrcReg::new(File::Memory, memory_type as i32)
    }

    /// Declares up to four words, or up to two 64-bit numbers with the low word first. Values that
    /// fit into an immediate that exists already go there.
    #[doc(alias = "ureg_DECL_immediate")]
    #[doc(alias = "ureg_DECL_immediate_f64")]
    #[doc(alias = "ureg_DECL_immediate_uint")]
    #[doc(alias = "ureg_DECL_immediate_int")]
    #[doc(alias = "ureg_DECL_immediate_uint64")]
    #[doc(alias = "ureg_DECL_immediate_int64")]
    pub fn immediate(&mut self, ty: ImmediateType, words: &[u32]) -> SrcReg {
        let step = match ty {
            ImmediateType::Float64 | ImmediateType::Uint64 | ImmediateType::Int64 => 2,
            _ => 1,
        };
        let found = self.immediates.iter_mut().enumerate().find_map(|(i, imm)| {
            (imm.value.ty == ty)
                .then(|| imm.match_or_expand(words, step))
                .flatten()
                .map(|swizzle| (i, swizzle))
        });
        let (index, mut swizzle) = found.unwrap_or_else(|| {
            let mut imm = PartialImmediate {
                value: Immediate { ty, words: [0; 4] },
                used: 0,
            };
            let swizzle = imm.match_or_expand(words, step).unwrap_or_default();
            if self.immediates.len() < MAX_IMMEDIATES {
                self.immediates.push(imm);
            } else {
                self.overflow = true;
            }
            (self.immediates.len() - 1, swizzle)
        });
        // Components without a value repeat the first one, so that a single value is a scalar.
        for i in words.len()..4 {
            swizzle[i] = swizzle[i % step];
        }
        SrcReg::new(File::Immediate, index as i32).swizzle(swizzle)
    }

    #[doc(alias = "ureg_imm4f")]
    pub fn immediate_f32(&mut self, values: &[f32]) -> SrcReg {
        let words: Vec<_> = values.iter().map(|v| v.to_bits()).collect();
        self.immediate(ImmediateType::Float32, &words)
    }

    #[doc(alias = "ureg_insn")]
    pub fn instruction(&mut self, opcode: Opcode, dst: &[DstReg], src: &[SrcReg], precise: bool) {
        self.push(Instruction {
            precise,
            ..instruction(opcode, dst, src)
        });
    }

    #[doc(alias = "ureg_tex_insn")]
    pub fn texture_instruction(
        &mut self,
        opcode: Opcode,
        dst: &[DstReg],
        src: &[SrcReg],
        texture: Texture,
    ) {
        self.push(Instruction {
            texture: Some(texture),
            ..instruction(opcode, dst, src)
        });
    }

    /// The only instructions that stay even if nothing is written, and that never saturate.
    #[doc(alias = "ureg_memory_insn")]
    pub fn memory_instruction(
        &mut self,
        opcode: Opcode,
        dst: &[DstReg],
        src: &[SrcReg],
        memory: Memory,
    ) {
        self.instructions.push(Instruction {
            saturate: false,
            memory: Some(memory),
            ..instruction(opcode, dst, src)
        });
    }

    fn push(&mut self, instruction: Instruction) {
        let written = |d: &Dst| d.write_mask != 0 || d.file == File::Null;
        if instruction.dst.first().is_none_or(written) {
            self.instructions.push(instruction);
        }
    }

    #[doc(alias = "ureg_get_tokens")]
    #[doc(alias = "ureg_finalize")]
    pub fn finish(mut self) -> Result<Program, TooManyRegisters> {
        if self.overflow {
            return Err(TooManyRegisters);
        }
        if matches!(self.stage, Stage::Vertex | Stage::TessEval) {
            self.property(Property::NextShader, Stage::Fragment.pipe_number());
        }
        let properties = Property::ALL.iter().zip(self.properties);
        let mut tokens: Vec<_> = properties
            .filter_map(|(&name, value)| Some(Token::Property(name, value?)))
            .collect();
        tokens.extend(self.declarations().into_iter().map(Token::Declaration));
        tokens.extend(self.immediates.iter().map(|i| Token::Immediate(i.value)));
        tokens.extend(self.instructions.into_iter().map(Token::Instruction));
        Ok(Program {
            stage: self.stage,
            tokens,
        })
    }

    fn declarations(&self) -> Vec<Declaration> {
        let mut list = Vec::new();
        if self.stage == Stage::Vertex {
            let declared = |i: &u32| self.vertex_inputs & (1 << i) != 0;
            for i in (0..MAX_VERTEX_INPUTS).filter(declared) {
                list.push(range(File::Input, i, i));
            }
        } else {
            for input in &self.inputs {
                for i in 0..input.size {
                    let decl = Declaration {
                        semantic: semantic(input.semantic, input.semantic_index + i, 0),
                        ..range(File::Input, input.first + i, input.first + i)
                    };
                    list.push(if self.stage == Stage::Fragment {
                        Declaration {
                            usage_mask: input.usage_mask,
                            interp: Some(input.interp),
                            ..decl
                        }
                    } else {
                        decl
                    });
                }
            }
        }
        for (i, &(name, index)) in self.system_values.iter().enumerate() {
            list.push(Declaration {
                semantic: semantic(name, index, 0),
                ..range(File::SystemValue, i as u32, i as u32)
            });
        }
        for output in &self.outputs {
            for i in 0..output.size {
                list.push(Declaration {
                    usage_mask: output.usage_mask,
                    semantic: semantic(output.semantic, output.semantic_index + i, output.streams),
                    invariant: output.invariant,
                    ..range(File::Output, output.first + i, output.first + i)
                });
            }
        }
        list.extend(self.samplers.iter().map(|&i| range(File::Sampler, i, i)));
        list.extend(self.sampler_views.iter().map(|&(i, view)| Declaration {
            sampler_view: Some(view),
            ..range(File::SamplerView, i, i)
        }));
        list.extend(self.images.iter().map(|&(i, image)| Declaration {
            image: Some(image),
            ..range(File::Image, i, i)
        }));
        list.extend(self.buffers.iter().map(|&(i, atomic)| Declaration {
            atomic,
            ..range(File::Buffer, i, i)
        }));
        for (i, &memory_type) in MemoryType::ALL.iter().enumerate() {
            if self.memories[i] {
                list.push(Declaration {
                    memory_type,
                    ..range(File::Memory, i as u32, i as u32)
                });
            }
        }
        for (buffer, ranges) in self.constants.iter().enumerate() {
            list.extend(ranges.iter().map(|&(first, last)| Declaration {
                dimension: Some(buffer as u16),
                ..range(File::Constant, first, last)
            }));
        }
        let ends = self.temps.iter().skip(1).map(|t| t.first);
        for (temp, end) in self.temps.iter().zip(ends.chain([self.num_temps])) {
            list.push(Declaration {
                local: temp.local,
                array_id: temp.array_id,
                ..range(File::Temporary, temp.first, end - 1)
            });
        }
        if self.num_addresses != 0 {
            list.push(range(File::Address, 0u16, self.num_addresses - 1));
        }
        list
    }
}

fn instruction(opcode: Opcode, dst: &[DstReg], src: &[SrcReg]) -> Instruction {
    Instruction {
        saturate: dst.first().is_some_and(|d| d.saturate),
        dst: dst.iter().map(|d| d.finish()).collect(),
        src: src.iter().map(|s| s.finish()).collect(),
        ..Instruction::new(opcode)
    }
}

/// Gives back `max` if there is no space for the value.
fn find_or_push<T, K: PartialEq>(
    list: &mut Vec<T>,
    max: usize,
    value: T,
    key: impl Fn(&T) -> K,
) -> usize {
    let found = list.iter().position(|v| key(v) == key(&value));
    found.unwrap_or_else(|| {
        if list.len() == max {
            return max;
        }
        list.push(value);
        list.len() - 1
    })
}

fn range(file: File, first: impl Into<u32>, last: impl Into<u32>) -> Declaration {
    Declaration {
        file,
        usage_mask: mask::XYZW,
        range: (first.into() as u16, last.into() as u16),
        ..Declaration::default()
    }
}

fn semantic(name: Semantic, index: u16, streams: u8) -> Option<SemanticIndex> {
    let streams = [0, 2, 4, 6].map(|shift| (streams >> shift) & 3);
    Some(SemanticIndex {
        name,
        index,
        streams,
    })
}

impl PartialImmediate {
    /// Finds a component for each value, in groups of `step` words. New values stay in the words
    /// even if a later one has no space, as in the original.
    fn match_or_expand(&mut self, values: &[u32], step: usize) -> Option<[u8; 4]> {
        let mut used = self.used;
        let words = &mut self.value.words;
        let mut swizzle = [0; 4];
        for (i, group) in values.chunks_exact(step).enumerate() {
            let same = words[..used].chunks_exact(step).position(|w| w == group);
            let start = if let Some(same) = same {
                same * step
            } else {
                words.get_mut(used..used + step)?.copy_from_slice(group);
                used += step;
                used - step
            };
            for k in 0..step {
                swizzle[i * step + k] = (start + k) as u8;
            }
        }
        self.used = used;
        Some(swizzle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediates_share_registers() {
        let mut b = Builder::new(Stage::Compute);
        let ty = ImmediateType::Uint32;
        assert_eq!(b.immediate(ty, &[1, 2, 3]).reg.swizzle, [0, 1, 2, 0]);
        // The first of these stays behind in the free component of the immediate before.
        let second = b.immediate(ty, &[4, 5]).reg;
        assert_eq!((second.index, second.swizzle), (1, [0, 1, 0, 0]));
        let third = b.immediate(ty, &[2]).reg;
        assert_eq!((third.index, third.swizzle), (0, [1; 4]));
        let words = b.immediates.iter().map(|i| i.value.words);
        assert_eq!(words.collect::<Vec<_>>(), [[1, 2, 3, 4], [4, 5, 0, 0]]);

        let double = b.immediate(ImmediateType::Float64, &[7, 8]).reg;
        assert_eq!((double.index, double.swizzle), (2, [0, 1, 0, 1]));
        let double = b.immediate(ImmediateType::Float64, &[9, 8, 7, 8]).reg;
        assert_eq!((double.index, double.swizzle), (2, [2, 3, 0, 1]));
    }

    #[test]
    fn too_many_immediates() {
        let mut b = Builder::new(Stage::Compute);
        for i in 0..=MAX_IMMEDIATES as u32 {
            b.immediate(ImmediateType::Uint32, &[i, !i, i | 1 << 20, i | 1 << 21]);
        }
        assert_eq!(b.finish(), Err(TooManyRegisters));
    }

    #[test]
    fn temporaries_are_declared_in_ranges() {
        let mut b = Builder::new(Stage::Compute);
        b.temporary();
        b.temporary();
        b.local_temporary();
        let array = b.array_temporary(3, true);
        assert_eq!((array.reg.index, array.array_id), (3, 1));
        b.local_temporary();
        let program = b.finish().unwrap();
        assert_eq!(
            program.to_string(),
            "COMP\n\
             DCL TEMP[0..1]\n\
             DCL TEMP[2], LOCAL\n\
             DCL TEMP[3..5], ARRAY(1), LOCAL\n\
             DCL TEMP[6], LOCAL\n"
        );
    }

    #[test]
    fn constants_grow_and_collapse() {
        let mut b = Builder::new(Stage::Compute);
        for i in [5, 6, 4] {
            b.constant(i);
        }
        assert_eq!(b.constants[0], [(4, 6)]);
        for i in 0..32 {
            b.constant(10 + 2 * i);
        }
        assert_eq!(b.constants[0], [(4, 72)]);
    }
}
