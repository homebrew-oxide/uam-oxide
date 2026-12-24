// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.
// Copyright 2009-2010 VMware, Inc.

//! The binary form: a header, then for each token one word with its kind and size and more words
//! for its parts. The fields of a word start at the lowest bit.

use std::fmt;

use uam_types::Stage;

use crate::token::*;
use crate::{Format, Opcode};

/// The words are not a valid program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError(&'static str);

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad {}", self.0)
    }
}

impl std::error::Error for DecodeError {}

type Result<T> = std::result::Result<T, DecodeError>;

const HEADER_SIZE: usize = 2;

const DECLARATION: u32 = 0;
const IMMEDIATE: u32 = 1;
const INSTRUCTION: u32 = 2;
const PROPERTY: u32 = 3;

/// Puts fields, given as value and width, into a word.
fn pack<const N: usize>(fields: [(u32, u32); N]) -> u32 {
    let mut word = 0;
    let mut shift = 0;
    for (value, width) in fields {
        word |= (value & (u32::MAX >> (32 - width))) << shift;
        shift += width;
    }
    word
}

struct Fields(u32);

impl Fields {
    fn take(&mut self, width: u32) -> u32 {
        let value = self.0 & (u32::MAX >> (32 - width));
        self.0 = self.0.checked_shr(width).unwrap_or(0);
        value
    }

    fn flag(&mut self) -> bool {
        self.take(1) != 0
    }

    fn index(&mut self) -> i16 {
        self.take(16) as u16 as i16
    }

    fn file(&mut self) -> Result<File> {
        File::from_number(self.take(4)).ok_or(DecodeError("register file"))
    }

    fn target(&mut self) -> Result<Target> {
        Target::from_number(self.take(8)).ok_or(DecodeError("texture target"))
    }

    fn format(&mut self) -> Result<Format> {
        Format::from_number(self.take(10)).ok_or(DecodeError("image format"))
    }

    fn return_type(&mut self, width: u32) -> Result<ReturnType> {
        ReturnType::from_number(self.take(width)).ok_or(DecodeError("return type"))
    }
}

struct Reader<'a> {
    words: std::slice::Iter<'a, u32>,
}

impl Reader<'_> {
    fn word(&mut self) -> Result<u32> {
        self.words.next().copied().ok_or(DecodeError("size"))
    }

    fn fields(&mut self) -> Result<Fields> {
        self.word().map(Fields)
    }

    fn token(&mut self) -> Result<Token> {
        let mut fields = self.fields()?;
        match fields.take(4) {
            DECLARATION => self.declaration(fields).map(Token::Declaration),
            IMMEDIATE => self.immediate(fields).map(Token::Immediate),
            INSTRUCTION => self.instruction(fields).map(Token::Instruction),
            PROPERTY => {
                if fields.take(8) != 2 {
                    return Err(DecodeError("property"));
                }
                let name = Property::from_number(fields.take(8)).ok_or(DecodeError("property"))?;
                Ok(Token::Property(name, self.word()?))
            }
            _ => Err(DecodeError("token type")),
        }
    }

    fn declaration(&mut self, mut fields: Fields) -> Result<Declaration> {
        fields.take(8);
        let file = fields.file()?;
        let usage_mask = fields.take(4) as u8;
        let has_dimension = fields.flag();
        let has_semantic = fields.flag();
        let has_interp = fields.flag();
        let invariant = fields.flag();
        let local = fields.flag();
        let has_array = fields.flag();
        let atomic = fields.flag();
        let memory_type =
            MemoryType::from_number(fields.take(2)).ok_or(DecodeError("memory type"))?;
        let mut range = self.fields()?;
        Ok(Declaration {
            file,
            usage_mask,
            range: (range.take(16) as u16, range.take(16) as u16),
            dimension: has_dimension
                .then(|| self.word())
                .transpose()?
                .map(|w| w as u16),
            interp: has_interp.then(|| self.interp()).transpose()?,
            semantic: has_semantic.then(|| self.semantic()).transpose()?,
            image: (file == File::Image).then(|| self.image()).transpose()?,
            sampler_view: (file == File::SamplerView)
                .then(|| self.sampler_view())
                .transpose()?,
            array_id: has_array
                .then(|| self.fields())
                .transpose()?
                .map(|mut f| f.take(10) as u16),
            invariant,
            local,
            atomic,
            memory_type,
        })
    }

    fn interp(&mut self) -> Result<Interp> {
        let mut fields = self.fields()?;
        Ok(Interp {
            mode: Interpolate::from_number(fields.take(4)).ok_or(DecodeError("interpolation"))?,
            location: InterpolateLoc::from_number(fields.take(2))
                .ok_or(DecodeError("interpolation"))?,
            cylindrical_wrap: fields.take(4) as u8,
        })
    }

    fn semantic(&mut self) -> Result<SemanticIndex> {
        let mut fields = self.fields()?;
        Ok(SemanticIndex {
            name: Semantic::from_number(fields.take(8)).ok_or(DecodeError("semantic"))?,
            index: fields.take(16) as u16,
            streams: std::array::from_fn(|_| fields.take(2) as u8),
        })
    }

    fn image(&mut self) -> Result<Image> {
        let mut fields = self.fields()?;
        Ok(Image {
            resource: fields.target()?,
            raw: fields.flag(),
            writable: fields.flag(),
            format: fields.format()?,
        })
    }

    fn sampler_view(&mut self) -> Result<SamplerView> {
        let mut fields = self.fields()?;
        let resource = fields.target()?;
        let mut return_types = [ReturnType::Unknown; 4];
        for ty in &mut return_types {
            *ty = fields.return_type(6)?;
        }
        Ok(SamplerView {
            resource,
            return_types,
        })
    }

    fn immediate(&mut self, mut fields: Fields) -> Result<Immediate> {
        if fields.take(14) != 5 {
            return Err(DecodeError("immediate"));
        }
        let ty = ImmediateType::from_number(fields.take(4)).ok_or(DecodeError("immediate"))?;
        let mut words = [0; 4];
        for word in &mut words {
            *word = self.word()?;
        }
        Ok(Immediate { ty, words })
    }

    fn instruction(&mut self, mut fields: Fields) -> Result<Instruction> {
        fields.take(8);
        let opcode = Opcode::from_number(fields.take(8)).ok_or(DecodeError("opcode"))?;
        let saturate = fields.flag();
        let num_dst = fields.take(2);
        let num_src = fields.take(4);
        let has_label = fields.flag();
        let has_texture = fields.flag();
        let has_memory = fields.flag();
        let precise = fields.flag();
        Ok(Instruction {
            opcode,
            saturate,
            precise,
            label: has_label
                .then(|| self.fields())
                .transpose()?
                .map(|mut f| f.take(24)),
            texture: has_texture.then(|| self.texture()).transpose()?,
            memory: has_memory.then(|| self.memory()).transpose()?,
            dst: (0..num_dst).map(|_| self.dst()).collect::<Result<_>>()?,
            src: (0..num_src).map(|_| self.src()).collect::<Result<_>>()?,
        })
    }

    fn texture(&mut self) -> Result<Texture> {
        let mut fields = self.fields()?;
        let target = fields.target()?;
        let num_offsets = fields.take(4);
        let return_type = fields.return_type(3)?;
        let offsets = (0..num_offsets).map(|_| {
            let mut fields = self.fields()?;
            Ok(TextureOffset {
                index: fields.index(),
                file: fields.file()?,
                swizzle: std::array::from_fn(|_| fields.take(2) as u8),
            })
        });
        Ok(Texture {
            target,
            return_type,
            offsets: offsets.collect::<Result<_>>()?,
        })
    }

    fn memory(&mut self) -> Result<Memory> {
        let mut fields = self.fields()?;
        Ok(Memory {
            qualifier: fields.take(4) as u8,
            target: fields.target()?,
            format: fields.format()?,
        })
    }

    fn dst(&mut self) -> Result<Dst> {
        let mut fields = self.fields()?;
        let file = fields.file()?;
        let write_mask = fields.take(4) as u8;
        let has_indirect = fields.flag();
        let has_dimension = fields.flag();
        Ok(Dst {
            file,
            index: fields.index(),
            write_mask,
            indirect: has_indirect.then(|| self.indirect()).transpose()?,
            dimension: has_dimension.then(|| self.dimension()).transpose()?,
        })
    }

    fn src(&mut self) -> Result<Src> {
        let mut fields = self.fields()?;
        let file = fields.file()?;
        let has_indirect = fields.flag();
        let has_dimension = fields.flag();
        Ok(Src {
            file,
            index: fields.index(),
            swizzle: std::array::from_fn(|_| fields.take(2) as u8),
            absolute: fields.flag(),
            negate: fields.flag(),
            indirect: has_indirect.then(|| self.indirect()).transpose()?,
            dimension: has_dimension.then(|| self.dimension()).transpose()?,
        })
    }

    fn indirect(&mut self) -> Result<Indirect> {
        let mut fields = self.fields()?;
        Ok(Indirect {
            file: fields.file()?,
            index: fields.index(),
            swizzle: fields.take(2) as u8,
            array_id: fields.take(10) as u16,
        })
    }

    fn dimension(&mut self) -> Result<Dimension> {
        let mut fields = self.fields()?;
        let has_indirect = fields.flag();
        fields.take(15);
        Ok(Dimension {
            index: fields.index(),
            indirect: has_indirect.then(|| self.indirect()).transpose()?,
        })
    }
}

fn put_registers(words: &mut Vec<u32>, indirect: Option<Indirect>, dimension: Option<Dimension>) {
    let put_indirect = |words: &mut Vec<u32>, indirect: Indirect| {
        words.push(pack([
            (indirect.file as u32, 4),
            (indirect.index as u32, 16),
            (indirect.swizzle.into(), 2),
            (indirect.array_id.into(), 10),
        ]));
    };
    if let Some(indirect) = indirect {
        put_indirect(words, indirect);
    }
    if let Some(dimension) = dimension {
        words.push(pack([
            (dimension.indirect.is_some().into(), 1),
            (0, 15),
            (dimension.index as u32, 16),
        ]));
        if let Some(indirect) = dimension.indirect {
            put_indirect(words, indirect);
        }
    }
}

impl Declaration {
    fn encode(&self, words: &mut Vec<u32>) {
        words.push(pack([(self.range.0.into(), 16), (self.range.1.into(), 16)]));
        words.extend(self.dimension.map(u32::from));
        words.extend(self.interp.map(|interp| {
            pack([
                (interp.mode as u32, 4),
                (interp.location as u32, 2),
                (interp.cylindrical_wrap.into(), 4),
            ])
        }));
        words.extend(self.semantic.map(|semantic| {
            let [x, y, z, w] = semantic.streams.map(u32::from);
            pack([
                (semantic.name as u32, 8),
                (semantic.index.into(), 16),
                (x, 2),
                (y, 2),
                (z, 2),
                (w, 2),
            ])
        }));
        words.extend(self.image.map(|image| {
            pack([
                (image.resource as u32, 8),
                (image.raw.into(), 1),
                (image.writable.into(), 1),
                (image.format as u32, 10),
            ])
        }));
        words.extend(self.sampler_view.map(|view| {
            let [x, y, z, w] = view.return_types.map(|ty| ty as u32);
            pack([(view.resource as u32, 8), (x, 6), (y, 6), (z, 6), (w, 6)])
        }));
        words.extend(self.array_id.map(u32::from));
    }

    fn first_word(&self, size: u32) -> u32 {
        pack([
            (DECLARATION, 4),
            (size, 8),
            (self.file as u32, 4),
            (self.usage_mask.into(), 4),
            (self.dimension.is_some().into(), 1),
            (self.semantic.is_some().into(), 1),
            (self.interp.is_some().into(), 1),
            (self.invariant.into(), 1),
            (self.local.into(), 1),
            (self.array_id.is_some().into(), 1),
            (self.atomic.into(), 1),
            (self.memory_type as u32, 2),
        ])
    }
}

impl Instruction {
    fn encode(&self, words: &mut Vec<u32>) {
        words.extend(self.label.map(|label| pack([(label, 24)])));
        if let Some(texture) = &self.texture {
            words.push(pack([
                (texture.target as u32, 8),
                (texture.offsets.len() as u32, 4),
                (texture.return_type as u32, 3),
            ]));
            words.extend(texture.offsets.iter().map(|offset| {
                let [x, y, z] = offset.swizzle.map(u32::from);
                pack([
                    (offset.index as u32, 16),
                    (offset.file as u32, 4),
                    (x, 2),
                    (y, 2),
                    (z, 2),
                ])
            }));
        }
        words.extend(self.memory.map(|memory| {
            pack([
                (memory.qualifier.into(), 4),
                (memory.target as u32, 8),
                (memory.format as u32, 10),
            ])
        }));
        for dst in &self.dst {
            words.push(pack([
                (dst.file as u32, 4),
                (dst.write_mask.into(), 4),
                (dst.indirect.is_some().into(), 1),
                (dst.dimension.is_some().into(), 1),
                (dst.index as u32, 16),
            ]));
            put_registers(words, dst.indirect, dst.dimension);
        }
        for src in &self.src {
            let [x, y, z, w] = src.swizzle.map(u32::from);
            words.push(pack([
                (src.file as u32, 4),
                (src.indirect.is_some().into(), 1),
                (src.dimension.is_some().into(), 1),
                (src.index as u32, 16),
                (x, 2),
                (y, 2),
                (z, 2),
                (w, 2),
                (src.absolute.into(), 1),
                (src.negate.into(), 1),
            ]));
            put_registers(words, src.indirect, src.dimension);
        }
    }

    fn first_word(&self, size: u32) -> u32 {
        pack([
            (INSTRUCTION, 4),
            (size, 8),
            (self.opcode as u32, 8),
            (self.saturate.into(), 1),
            (self.dst.len() as u32, 2),
            (self.src.len() as u32, 4),
            (self.label.is_some().into(), 1),
            (self.texture.is_some().into(), 1),
            (self.memory.is_some().into(), 1),
            (self.precise.into(), 1),
        ])
    }
}

impl Program {
    pub fn encode(&self) -> Vec<u32> {
        let mut words = vec![0; HEADER_SIZE];
        for token in &self.tokens {
            let start = words.len();
            words.push(0);
            match token {
                Token::Declaration(declaration) => declaration.encode(&mut words),
                Token::Immediate(immediate) => words.extend(immediate.words),
                Token::Instruction(instruction) => instruction.encode(&mut words),
                Token::Property(_, value) => words.push(*value),
            }
            let size = (words.len() - start) as u32;
            words[start] = match token {
                // The array word is not part of the size of a declaration, and an instruction does
                // not count its first word.
                Token::Declaration(declaration) => {
                    declaration.first_word(size - u32::from(declaration.array_id.is_some()))
                }
                Token::Immediate(immediate) => {
                    pack([(IMMEDIATE, 4), (size, 14), (immediate.ty as u32, 4)])
                }
                Token::Instruction(instruction) => instruction.first_word(size - 1),
                Token::Property(name, _) => pack([(PROPERTY, 4), (size, 8), (*name as u32, 8)]),
            };
        }
        words[0] = pack([
            (HEADER_SIZE as u32, 8),
            ((words.len() - HEADER_SIZE) as u32, 24),
        ]);
        words[1] = self.stage.pipe_number();
        words
    }

    #[doc(alias = "tgsi_parse_token")]
    pub fn decode(words: &[u32]) -> Result<Self> {
        let mut reader = Reader {
            words: words.iter(),
        };
        let mut header = reader.fields()?;
        if header.take(8) as usize != HEADER_SIZE
            || header.take(24) as usize + HEADER_SIZE != words.len()
        {
            return Err(DecodeError("header"));
        }
        let stage = Stage::PIPE_ORDER
            .get(reader.word()? as usize)
            .copied()
            .ok_or(DecodeError("stage"))?;
        let mut tokens = Vec::new();
        while !reader.words.as_slice().is_empty() {
            tokens.push(reader.token()?);
        }
        Ok(Self { stage, tokens })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a color from an array of constant buffer 2.
    fn shader() -> Program {
        let mut load = Instruction::new(Opcode::Mov);
        load.saturate = true;
        load.dst.push(Dst {
            file: File::Output,
            write_mask: mask::X | mask::W,
            ..Dst::default()
        });
        load.src.push(Src {
            file: File::Constant,
            index: 3,
            swizzle: [0, 1, 2, 2],
            negate: true,
            indirect: Some(Indirect {
                file: File::Address,
                ..Indirect::default()
            }),
            dimension: Some(Dimension {
                index: 2,
                indirect: None,
            }),
            ..Src::default()
        });
        Program {
            stage: Stage::Fragment,
            tokens: vec![
                Token::Property(Property::FsCoordOrigin, 1),
                Token::Immediate(Immediate {
                    ty: ImmediateType::Uint32,
                    words: [1, 2, 3, 4],
                }),
                Token::Instruction(load),
                Token::Instruction(Instruction::new(Opcode::End)),
            ],
        }
    }

    #[test]
    fn round_trip() {
        let shader = shader();
        let words = shader.encode();
        assert_eq!(words[1], 1, "number of the stage");
        assert_eq!(Program::decode(&words).unwrap(), shader);
        let text = shader.to_string();
        assert!(text.starts_with("FRAG\n"), "{text}");
        assert!(
            text.contains("MOV_SAT OUT[0].xw, -CONST[2][ADDR[0].x+3].xyzz\n"),
            "{text}"
        );
    }

    #[test]
    fn broken_words() {
        let words = shader().encode();
        for len in 0..words.len() {
            assert!(Program::decode(&words[..len]).is_err());
        }
        for at in 0..words.len() {
            for bit in 0..32 {
                let mut words = words.clone();
                words[at] ^= 1 << bit;
                // Many changes give another shader, but none may panic.
                let _ = Program::decode(&words).map(|shader| shader.to_string());
            }
        }
    }
}
