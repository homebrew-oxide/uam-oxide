// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! What the names of TGSI mean in the machine IR.

use uam_nv50::{CacheMode, CondCode, DataFile, DataType, ImgFormat, Op, SysVal, TexTarget, sub_op};
use uam_tgsi::{File, Format, Instruction, Opcode, Semantic, Src, Target, TextureOffset, memory};

#[doc(alias = "translateOpcode")]
pub(crate) fn operation(opcode: Opcode) -> Op {
    use Opcode as T;
    match opcode {
        T::Mov => Op::Mov,
        T::Rcp | T::Drcp => Op::Rcp,
        T::Drsq => Op::Rsq,
        T::Sqrt | T::Dsqrt => Op::Sqrt,
        T::Mul | T::Umul | T::Dmul | T::U64mul | T::ImulHi | T::UmulHi => Op::Mul,
        T::Add | T::Uadd | T::Dadd | T::U64add => Op::Add,
        T::Min | T::Imin | T::Umin | T::Dmin | T::I64min | T::U64min => Op::Min,
        T::Max | T::Imax | T::Umax | T::Dmax | T::I64max | T::U64max => Op::Max,
        T::Mad | T::Umad | T::Dmad => Op::Mad,
        T::Fma | T::Dfma => Op::Fma,
        T::Div | T::Idiv | T::Udiv | T::Ddiv => Op::Div,
        T::Mod | T::Umod => Op::Mod,
        T::Flr | T::Dflr => Op::Floor,
        T::Ceil | T::Dceil => Op::Ceil,
        T::Trunc | T::Dtrunc => Op::Trunc,
        T::Iabs | T::Dabs => Op::Abs,
        T::Ineg | T::Dneg => Op::Neg,
        T::Ex2 => Op::Ex2,
        T::Lg2 => Op::Lg2,
        T::Pow => Op::Pow,
        T::Cos => Op::Cos,
        T::Sin => Op::Sin,
        T::Ddx | T::DdxFine => Op::Dfdx,
        T::Ddy | T::DdyFine => Op::Dfdy,
        T::Not => Op::Not,
        T::And => Op::And,
        T::Or => Op::Or,
        T::Xor => Op::Xor,
        T::Shl | T::U64shl => Op::Shl,
        T::Ishr | T::Ushr | T::I64shr | T::U64shr => Op::Shr,
        T::Tex | T::Txp | T::Tex2 => Op::Tex,
        T::Txd => Op::Txd,
        T::Txb | T::Txb2 => Op::Txb,
        T::Txl | T::TexLz | T::Txl2 => Op::Txl,
        T::Txf | T::TxfLz => Op::Txf,
        T::Tg4 => Op::Txg,
        T::Lodq => Op::Txlq,
        T::Emit => Op::Emit,
        T::Endprim => Op::Restart,
        T::VoteAll | T::VoteAny | T::VoteEq | T::Ballot => Op::Vote,
        T::ReadInvoc | T::ReadFirst => Op::Shfl,
        _ if set_cond(opcode).is_some() => Op::Set,
        _ => Op::Nop,
    }
}

/// The type of the operands.
#[doc(alias = "inferSrcType")]
pub(crate) fn src_type(opcode: Opcode) -> DataType {
    use Opcode as T;
    match opcode {
        T::Uif
        | T::And
        | T::Or
        | T::Xor
        | T::Not
        | T::Shl
        | T::U2f
        | T::U2d
        | T::U2i64
        | T::Uadd
        | T::Udiv
        | T::Umod
        | T::Umad
        | T::Umul
        | T::UmulHi
        | T::Umax
        | T::Umin
        | T::Useq
        | T::Usge
        | T::Uslt
        | T::Usne
        | T::Ushr
        | T::Atomuadd
        | T::Atomxchg
        | T::Atomcas
        | T::Atomand
        | T::Atomor
        | T::Atomxor
        | T::Atomumin
        | T::Atomumax
        | T::Ubfe
        | T::Umsb
        | T::Up2h
        | T::VoteAll
        | T::VoteAny
        | T::VoteEq => DataType::U32,
        T::I2f
        | T::I2d
        | T::I2i64
        | T::Idiv
        | T::ImulHi
        | T::Imax
        | T::Imin
        | T::Iabs
        | T::Ineg
        | T::Isge
        | T::Ishr
        | T::Islt
        | T::Issg
        | T::Mod
        | T::Uarl
        | T::Atomimin
        | T::Atomimax
        | T::Ibfe
        | T::Imsb => DataType::S32,
        T::D2f
        | T::D2i
        | T::D2u
        | T::D2i64
        | T::D2u64
        | T::Dabs
        | T::Dneg
        | T::Dadd
        | T::Dmul
        | T::Ddiv
        | T::Dmax
        | T::Dmin
        | T::Dslt
        | T::Dsge
        | T::Dseq
        | T::Dsne
        | T::Drcp
        | T::Dsqrt
        | T::Dmad
        | T::Dfma
        | T::Dfrac
        | T::Drsq
        | T::Dtrunc
        | T::Dceil
        | T::Dflr
        | T::Dround => DataType::F64,
        T::U64seq
        | T::U64sne
        | T::U64slt
        | T::U64sge
        | T::U64min
        | T::U64max
        | T::U64add
        | T::U64mul
        | T::U64shl
        | T::U64shr
        | T::U642f
        | T::U642d => DataType::U64,
        T::I64abs
        | T::I64ssg
        | T::I64neg
        | T::I64slt
        | T::I64sge
        | T::I64min
        | T::I64max
        | T::I64shr
        | T::I642f
        | T::I642d => DataType::S64,
        _ => DataType::F32,
    }
}

/// The type of the result.
#[doc(alias = "inferDstType")]
pub(crate) fn dst_type(opcode: Opcode) -> DataType {
    use Opcode as T;
    match opcode {
        T::D2u
        | T::F2u
        | T::Fseq
        | T::Fsge
        | T::Fslt
        | T::Fsne
        | T::Dseq
        | T::Dsge
        | T::Dslt
        | T::Dsne
        | T::I64slt
        | T::I64sge
        | T::U64seq
        | T::U64sne
        | T::U64slt
        | T::U64sge
        | T::Pk2h => DataType::U32,
        T::D2i | T::F2i => DataType::S32,
        T::I2f | T::U2f | T::D2f | T::I642f | T::U642f | T::Up2h => DataType::F32,
        T::I2d | T::U2d | T::F2d | T::I642d | T::U642d => DataType::F64,
        T::I2i64 | T::U2i64 | T::F2i64 | T::D2i64 => DataType::S64,
        T::F2u64 | T::D2u64 => DataType::U64,
        _ => src_type(opcode),
    }
}

/// The condition of a comparison.
#[doc(alias = "getSetCond")]
pub(crate) fn set_cond(opcode: Opcode) -> Option<CondCode> {
    use Opcode as T;
    match opcode {
        T::Slt | T::Islt | T::Uslt | T::Fslt | T::Dslt | T::I64slt | T::U64slt => {
            Some(CondCode::LT)
        }
        T::Sge | T::Isge | T::Usge | T::Fsge | T::Dsge | T::I64sge | T::U64sge => {
            Some(CondCode::GE)
        }
        T::Seq | T::Useq | T::Fseq | T::Dseq | T::U64seq => Some(CondCode::EQ),
        T::Sne | T::Fsne | T::Dsne | T::U64sne => Some(CondCode::NEU),
        T::Usne => Some(CondCode::NE),
        _ => None,
    }
}

/// The value of [`Insn::sub_op`](uam_nv50::Insn::sub_op) for an atomic operation.
#[doc(alias = "opcodeToSubOp")]
pub(crate) fn atomic_op(opcode: Opcode) -> Option<u16> {
    match opcode {
        Opcode::Atomuadd => Some(sub_op::ATOM_ADD),
        Opcode::Atomxchg => Some(sub_op::ATOM_EXCH),
        Opcode::Atomcas => Some(sub_op::ATOM_CAS),
        Opcode::Atomand => Some(sub_op::ATOM_AND),
        Opcode::Atomor => Some(sub_op::ATOM_OR),
        Opcode::Atomxor => Some(sub_op::ATOM_XOR),
        Opcode::Atomumin | Opcode::Atomimin => Some(sub_op::ATOM_MIN),
        Opcode::Atomumax | Opcode::Atomimax => Some(sub_op::ATOM_MAX),
        _ => None,
    }
}

/// The components of an operand that an instruction reads.
#[doc(alias = "srcMask")]
pub(crate) fn src_mask(insn: &Instruction, s: usize) -> u8 {
    use Opcode as T;
    let mask = insn.dst.first().map_or(0, |dst| dst.write_mask);
    match insn.opcode {
        T::Cos | T::Sin => mask & 8 | u8::from(mask & 7 != 0),
        T::Dp2 | T::Pk2h => 3,
        T::Dp3 => 7,
        T::Dp4 | T::KillIf => 0xf,
        T::Ex2 | T::Lg2 | T::Pow | T::Rcp | T::Rsq | T::If | T::Uif | T::Txq | T::Up2h => 1,
        T::Tex2 | T::Txb2 | T::Txl2 => {
            if s == 0 {
                0xf
            } else {
                3
            }
        }
        T::Tex
        | T::Txb
        | T::Txd
        | T::Txl
        | T::Txp
        | T::Txf
        | T::Tg4
        | T::TexLz
        | T::TxfLz
        | T::Lodq => {
            let mask = match insn.opcode {
                T::Tex | T::TexLz | T::TxfLz | T::Txd => 7,
                _ => 0xf,
            };
            match insn.texture.as_ref().map(|texture| texture.target) {
                Some(Target::D1) => mask & 9,
                Some(Target::Shadow1D) => mask & 0xd,
                Some(Target::D1Array | Target::D2 | Target::Rect) => mask & 0xb,
                Some(
                    Target::CubeArray
                    | Target::Shadow2DArray
                    | Target::ShadowCube
                    | Target::ShadowCubeArray,
                ) => mask | 8,
                _ => mask,
            }
        }
        T::D2i
        | T::D2u
        | T::D2f
        | T::Dslt
        | T::Dsge
        | T::Dseq
        | T::Dsne
        | T::U64seq
        | T::U64sne
        | T::I64slt
        | T::U64slt
        | T::I64sge
        | T::U64sge
        | T::I642f
        | T::U642f => {
            if mask.count_ones() == 1 {
                3
            } else {
                0xf
            }
        }
        T::I2d | T::U2d | T::F2d => u8::from(mask & 3 == 3) | u8::from(mask & 0xc == 0xc) << 1,
        _ => mask,
    }
}

#[doc(alias = "translateFile")]
pub(crate) fn data_file(file: File) -> DataFile {
    match file {
        File::Constant => DataFile::MemoryConst,
        File::Input => DataFile::ShaderInput,
        File::Output => DataFile::ShaderOutput,
        File::Temporary => DataFile::Gpr,
        File::Address => DataFile::Address,
        File::Immediate => DataFile::Immediate,
        File::SystemValue => DataFile::SystemValue,
        File::Buffer => DataFile::MemoryBuffer,
        File::Image | File::Memory => DataFile::MemoryGlobal,
        _ => DataFile::Null,
    }
}

#[doc(alias = "translateSysVal")]
pub(crate) fn system_value(semantic: Semantic) -> Option<SysVal> {
    Some(match semantic {
        Semantic::Face => SysVal::Face,
        Semantic::PSize => SysVal::PointSize,
        Semantic::PrimId => SysVal::PrimitiveId,
        Semantic::InstanceId => SysVal::InstanceId,
        Semantic::VertexId => SysVal::VertexId,
        Semantic::GridSize => SysVal::NCtaId,
        Semantic::BlockId => SysVal::CtaId,
        Semantic::BlockSize => SysVal::NTid,
        Semantic::ThreadId => SysVal::Tid,
        Semantic::SampleId => SysVal::SampleIndex,
        Semantic::SamplePos => SysVal::SamplePos,
        Semantic::SampleMask => SysVal::SampleMask,
        Semantic::InvocationId => SysVal::InvocationId,
        Semantic::TessCoord => SysVal::TessCoord,
        Semantic::TessOuter => SysVal::TessOuter,
        Semantic::TessInner => SysVal::TessInner,
        Semantic::VerticesIn => SysVal::VertexCount,
        Semantic::HelperInvocation => SysVal::ThreadKill,
        Semantic::BaseVertex => SysVal::BaseVertex,
        Semantic::BaseInstance => SysVal::BaseInstance,
        Semantic::DrawId => SysVal::DrawId,
        Semantic::WorkDim => SysVal::WorkDim,
        Semantic::SubgroupInvocation => SysVal::LaneId,
        Semantic::SubgroupEqMask => SysVal::LaneMaskEq,
        Semantic::SubgroupLtMask => SysVal::LaneMaskLt,
        Semantic::SubgroupLeMask => SysVal::LaneMaskLe,
        Semantic::SubgroupGtMask => SysVal::LaneMaskGt,
        Semantic::SubgroupGeMask => SysVal::LaneMaskGe,
        _ => return None,
    })
}

#[doc(alias = "translateTexture")]
pub(crate) fn tex_target(target: Target) -> TexTarget {
    match target {
        Target::Buffer => TexTarget::Buffer,
        Target::D1 => TexTarget::D1,
        Target::D2 | Target::Unknown => TexTarget::D2,
        Target::D2Msaa => TexTarget::D2Ms,
        Target::D3 => TexTarget::D3,
        Target::Cube => TexTarget::Cube,
        Target::Rect => TexTarget::Rect,
        Target::D1Array => TexTarget::D1Array,
        Target::D2Array => TexTarget::D2Array,
        Target::D2ArrayMsaa => TexTarget::D2MsArray,
        Target::CubeArray => TexTarget::CubeArray,
        Target::Shadow1D => TexTarget::D1Shadow,
        Target::Shadow2D => TexTarget::D2Shadow,
        Target::ShadowCube => TexTarget::CubeShadow,
        Target::ShadowRect => TexTarget::RectShadow,
        Target::Shadow1DArray => TexTarget::D1ArrayShadow,
        Target::Shadow2DArray => TexTarget::D2ArrayShadow,
        Target::ShadowCubeArray => TexTarget::CubeArrayShadow,
    }
}

#[doc(alias = "translateCacheMode")]
pub(crate) fn cache_mode(insn: &Instruction) -> CacheMode {
    let qualifier = insn.memory.map_or(0, |memory| memory.qualifier);
    if qualifier & memory::VOLATILE != 0 {
        CacheMode::Cv
    } else if qualifier & memory::COHERENT != 0 {
        CacheMode::Cg
    } else {
        CacheMode::Ca
    }
}

#[doc(alias = "translateImgFormat")]
pub(crate) fn image_format(format: Format) -> ImgFormat {
    match format {
        Format::R32G32B32A32Float => ImgFormat::Rgba32F,
        Format::R16G16B16A16Float => ImgFormat::Rgba16F,
        Format::R32G32Float => ImgFormat::Rg32F,
        Format::R16G16Float => ImgFormat::Rg16F,
        Format::R11G11B10Float => ImgFormat::R11G11B10F,
        Format::R32Float => ImgFormat::R32F,
        Format::R16Float => ImgFormat::R16F,
        Format::R32G32B32A32Uint => ImgFormat::Rgba32Ui,
        Format::R16G16B16A16Uint => ImgFormat::Rgba16Ui,
        Format::R10G10B10A2Uint => ImgFormat::Rgb10A2Ui,
        Format::R8G8B8A8Uint => ImgFormat::Rgba8Ui,
        Format::R32G32Uint => ImgFormat::Rg32Ui,
        Format::R16G16Uint => ImgFormat::Rg16Ui,
        Format::R8G8Uint => ImgFormat::Rg8Ui,
        Format::R32Uint => ImgFormat::R32Ui,
        Format::R16Uint => ImgFormat::R16Ui,
        Format::R8Uint => ImgFormat::R8Ui,
        Format::R32G32B32A32Sint => ImgFormat::Rgba32I,
        Format::R16G16B16A16Sint => ImgFormat::Rgba16I,
        Format::R8G8B8A8Sint => ImgFormat::Rgba8I,
        Format::R32G32Sint => ImgFormat::Rg32I,
        Format::R16G16Sint => ImgFormat::Rg16I,
        Format::R8G8Sint => ImgFormat::Rg8I,
        Format::R32Sint => ImgFormat::R32I,
        Format::R16Sint => ImgFormat::R16I,
        Format::R8Sint => ImgFormat::R8I,
        Format::R16G16B16A16Unorm => ImgFormat::Rgba16,
        Format::R10G10B10A2Unorm => ImgFormat::Rgb10A2,
        Format::R8G8B8A8Unorm => ImgFormat::Rgba8,
        Format::R16G16Unorm => ImgFormat::Rg16,
        Format::R8G8Unorm => ImgFormat::Rg8,
        Format::R16Unorm => ImgFormat::R16,
        Format::R8Unorm => ImgFormat::R8,
        Format::R16G16B16A16Snorm => ImgFormat::Rgba16Snorm,
        Format::R8G8B8A8Snorm => ImgFormat::Rgba8Snorm,
        Format::R16G16Snorm => ImgFormat::Rg16Snorm,
        Format::R8G8Snorm => ImgFormat::Rg8Snorm,
        Format::R16Snorm => ImgFormat::R16Snorm,
        Format::R8Snorm => ImgFormat::R8Snorm,
        _ => ImgFormat::None,
    }
}

/// The offset of a texture instruction as an operand.
#[doc(alias = "offsetToSrc")]
pub(crate) fn offset_src(offset: &TextureOffset) -> Src {
    let [x, y, z] = offset.swizzle;
    Src {
        file: offset.file,
        index: offset.index,
        swizzle: [x, y, z, 0],
        ..Src::default()
    }
}
