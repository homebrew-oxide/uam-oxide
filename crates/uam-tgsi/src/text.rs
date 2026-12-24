// SPDX-License-Identifier: MIT
// Copyright 2007-2008 VMware, Inc.

use std::fmt::{self, Display, Formatter, Write};

use uam_types::Stage;

use crate::Opcode;
use crate::token::*;

const SWIZZLE: [char; 4] = ['x', 'y', 'z', 'w'];

/// A value of an enum, or its number if the enum does not have it.
fn name_or_number(name: Option<&'static str>, number: u32) -> impl Display {
    fmt::from_fn(move |f| match name {
        Some(name) => f.write_str(name),
        None => write!(f, "{number}"),
    })
}

fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Vertex => "VERT",
        Stage::Fragment => "FRAG",
        Stage::Geometry => "GEOM",
        Stage::TessCtrl => "TESS_CTRL",
        Stage::TessEval => "TESS_EVAL",
        Stage::Compute => "COMP",
    }
}

fn write_mask(f: &mut Formatter<'_>, mask: u8) -> fmt::Result {
    if mask != mask::XYZW {
        f.write_char('.')?;
        for (component, letter) in SWIZZLE.into_iter().enumerate() {
            if mask & 1 << component != 0 {
                f.write_char(letter)?;
            }
        }
    }
    Ok(())
}

/// The index behind a register name, with the value of another register added.
fn write_index(f: &mut Formatter<'_>, index: i16, indirect: Option<Indirect>) -> fmt::Result {
    let Some(indirect) = indirect else {
        return write!(f, "[{index}]");
    };
    let letter = SWIZZLE[usize::from(indirect.swizzle)];
    write!(f, "[{}[{}].{letter}", indirect.file.name(), indirect.index)?;
    if index != 0 {
        write!(f, "{index:+}")?;
    }
    f.write_char(']')?;
    if indirect.array_id != 0 {
        write!(f, "({})", indirect.array_id)?;
    }
    Ok(())
}

fn write_register(
    f: &mut Formatter<'_>,
    file: File,
    index: i16,
    indirect: Option<Indirect>,
    dimension: Option<Dimension>,
) -> fmt::Result {
    f.write_str(file.name())?;
    if let Some(dimension) = dimension {
        write_index(f, dimension.index, dimension.indirect)?;
    }
    write_index(f, index, indirect)
}

impl Display for Dst {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write_register(f, self.file, self.index, self.indirect, self.dimension)?;
        write_mask(f, self.write_mask)
    }
}

impl Display for Src {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let bar = if self.absolute { "|" } else { "" };
        write!(f, "{}{bar}", if self.negate { "-" } else { "" })?;
        write_register(f, self.file, self.index, self.indirect, self.dimension)?;
        if self.swizzle != [0, 1, 2, 3] {
            f.write_char('.')?;
            for component in self.swizzle {
                f.write_char(SWIZZLE[usize::from(component)])?;
            }
        }
        f.write_str(bar)
    }
}

impl Declaration {
    fn write(&self, f: &mut Formatter<'_>, stage: Stage) -> fmt::Result {
        let patch = matches!(
            self.semantic_name(),
            Semantic::Patch | Semantic::TessInner | Semantic::TessOuter | Semantic::PrimId
        );
        write!(f, "DCL {}", self.file.name())?;
        let per_vertex = match self.file {
            File::Input => {
                stage == Stage::Geometry
                    || !patch && matches!(stage, Stage::TessCtrl | Stage::TessEval)
            }
            File::Output => !patch && stage == Stage::TessCtrl,
            _ => false,
        };
        if per_vertex {
            f.write_str("[]")?;
        }
        if let Some(dimension) = self.dimension {
            write!(f, "[{dimension}]")?;
        }
        let (first, last) = self.range;
        write!(f, "[{first}")?;
        if first != last {
            write!(f, "..{last}")?;
        }
        f.write_char(']')?;
        write_mask(f, self.usage_mask)?;
        if let Some(array_id) = self.array_id {
            write!(f, ", ARRAY({array_id})")?;
        }
        if self.local {
            f.write_str(", LOCAL")?;
        }
        if let Some(semantic) = self.semantic {
            write!(f, ", {}", semantic.name.name())?;
            if semantic.index != 0
                || matches!(semantic.name, Semantic::TexCoord | Semantic::Generic)
            {
                write!(f, "[{}]", semantic.index)?;
            }
            if semantic.streams != [0; 4] {
                let [x, y, z, w] = semantic.streams;
                write!(f, ", STREAM({x}, {y}, {z}, {w})")?;
            }
        }
        if let Some(image) = self.image {
            write!(f, ", {}, {}", image.resource.name(), image.format.name())?;
            if image.writable {
                f.write_str(", WR")?;
            }
            if image.raw {
                f.write_str(", RAW")?;
            }
        }
        if self.file == File::Buffer && self.atomic {
            f.write_str(", ATOMIC")?;
        }
        if self.file == File::Memory {
            write!(f, ", {}", self.memory_type.name())?;
        }
        if let Some(view) = self.sampler_view {
            write!(f, ", {}", view.resource.name())?;
            let same = view
                .return_types
                .iter()
                .all(|&ty| ty == view.return_types[0]);
            for ty in &view.return_types[..if same { 1 } else { 4 }] {
                write!(f, ", {}", ty.name())?;
            }
        }
        if let Some(interp) = self.interp {
            if stage == Stage::Fragment && self.file == File::Input {
                write!(f, ", {}", interp.mode.name())?;
            }
            if interp.location != InterpolateLoc::Center {
                write!(f, ", {}", interp.location.name())?;
            }
            if interp.cylindrical_wrap != 0 {
                f.write_str(", CYLWRAP_")?;
                for (component, letter) in ['X', 'Y', 'Z', 'W'].into_iter().enumerate() {
                    if interp.cylindrical_wrap & 1 << component != 0 {
                        f.write_char(letter)?;
                    }
                }
            }
        }
        if self.invariant {
            f.write_str(", INVARIANT")?;
        }
        Ok(())
    }
}

impl Display for Immediate {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {{", self.ty.name())?;
        let words = self.words;
        let pairs = [0, 2].map(|i| u64::from(words[i]) | u64::from(words[i + 1]) << 32);
        match self.ty {
            ImmediateType::Float32 => {
                write!(
                    f,
                    "0x{:08x}, 0x{:08x}, 0x{:08x}, 0x{:08x}",
                    words[0], words[1], words[2], words[3]
                )
            }
            ImmediateType::Uint32 => {
                write!(f, "{}, {}, {}, {}", words[0], words[1], words[2], words[3])
            }
            ImmediateType::Int32 => {
                let [x, y, z, w] = words.map(|word| word as i32);
                write!(f, "{x}, {y}, {z}, {w}")
            }
            ImmediateType::Float64 => {
                let [x, y] = pairs.map(|pair| fixed(f64::from_bits(pair)));
                write!(f, "{x}, {y}")
            }
            ImmediateType::Uint64 => write!(f, "{}, {}", pairs[0], pairs[1]),
            ImmediateType::Int64 => write!(f, "{}, {}", pairs[0] as i64, pairs[1] as i64),
        }?;
        f.write_char('}')
    }
}

/// `%10.8f`
fn fixed(value: f64) -> impl Display {
    fmt::from_fn(move |f| {
        if value.is_nan() {
            write!(f, "{:>10}", "nan")
        } else {
            write!(f, "{value:10.8}")
        }
    })
}

fn write_property(f: &mut Formatter<'_>, name: Property, value: u32) -> fmt::Result {
    write!(f, "PROPERTY {} ", name.name())?;
    let text = match name {
        Property::GsInputPrim | Property::GsOutputPrim => {
            Primitive::from_number(value).map(Primitive::name)
        }
        Property::FsCoordOrigin => CoordOrigin::from_number(value).map(CoordOrigin::name),
        Property::FsCoordPixelCenter => PixelCenter::from_number(value).map(PixelCenter::name),
        Property::NextShader => Stage::PIPE_ORDER
            .get(value as usize)
            .copied()
            .map(stage_name),
        _ => return write!(f, "{}", value as i32),
    };
    write!(f, "{}", name_or_number(text, value))
}

impl Display for Instruction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.opcode.name())?;
        if self.saturate {
            f.write_str("_SAT")?;
        }
        if self.precise {
            f.write_str("_PRECISE")?;
        }
        let mut separator = " ";
        for dst in &self.dst {
            write!(f, "{separator}{dst}")?;
            separator = ", ";
        }
        for src in &self.src {
            write!(f, "{separator}{src}")?;
            separator = ", ";
        }
        if let Some(texture) = &self.texture {
            if !(Opcode::Sample as u8..=Opcode::Gather4 as u8).contains(&(self.opcode as u8)) {
                write!(f, ", {}", texture.target.name())?;
            }
            for offset in &texture.offsets {
                let [x, y, z] = offset
                    .swizzle
                    .map(|component| SWIZZLE[usize::from(component)]);
                write!(f, ", {}[{}].{x}{y}{z}", offset.file.name(), offset.index)?;
            }
        }
        if let Some(memory) = self.memory {
            for (bit, name) in ["COHERENT", "RESTRICT", "VOLATILE", "STREAM_CACHE_POLICY"]
                .iter()
                .enumerate()
            {
                if memory.qualifier & 1 << bit != 0 {
                    write!(f, ", {name}")?;
                }
            }
            if memory.target != Target::Buffer {
                write!(f, ", {}", memory.target.name())?;
            }
            if memory.format != crate::Format::None {
                write!(f, ", {}", memory.format.name())?;
            }
        }
        if let Some(label) = self.label
            && matches!(
                self.opcode,
                Opcode::If
                    | Opcode::Uif
                    | Opcode::Else
                    | Opcode::Bgnloop
                    | Opcode::Endloop
                    | Opcode::Cal
                    | Opcode::Bgnsub
            )
        {
            write!(f, " :{label}")?;
        }
        Ok(())
    }
}

// The text that `uam --tgsi` writes, `tgsi_dump` in the original.
impl Display for Program {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", stage_name(self.stage))?;
        let mut immediates = 0;
        let mut instructions = 0;
        let mut indent = 0i32;
        for token in &self.tokens {
            match token {
                Token::Declaration(declaration) => declaration.write(f, self.stage)?,
                Token::Immediate(immediate) => {
                    write!(f, "IMM[{immediates}] {immediate}")?;
                    immediates += 1;
                }
                Token::Instruction(instruction) => {
                    let info = instruction.opcode.info();
                    indent -= i32::from(info.pre_dedent);
                    write!(
                        f,
                        "{instructions:3}: {:width$}{instruction}",
                        "",
                        width = 2 * indent.max(0) as usize
                    )?;
                    indent += i32::from(info.post_indent);
                    instructions += 1;
                }
                Token::Property(name, value) => write_property(f, *name, *value)?,
            }
            f.write_char('\n')?;
        }
        Ok(())
    }
}
