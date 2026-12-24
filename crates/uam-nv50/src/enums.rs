// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::ops::{BitAnd, BitOr, BitXor, Mul, MulAssign};

use uam_types::{named_enum, numbered_enum};

use crate::{Op, Storage};

/// Values of [`Insn::sub_op`](crate::Insn::sub_op), which mean something else for each operation.
pub mod sub_op {
    pub const MUL_HIGH: u16 = 1;
    pub const EMIT_RESTART: u16 = 1;
    pub const LDC_IL: u16 = 1;
    pub const LDC_IS: u16 = 2;
    pub const LDC_ISL: u16 = 3;
    pub const SHIFT_WRAP: u16 = 1;
    pub const SHIFT_HIGH: u16 = 2;
    pub const EMU_PRERET: u16 = 1;
    pub const MOV_FINAL: u16 = 1;
    pub const EXTBF_REV: u16 = 1;
    pub const BFIND_SAMT: u16 = 1;
    pub const RCPRSQ_64H: u16 = 1;
    pub const PERMT_F4E: u16 = 1;
    pub const PERMT_B4E: u16 = 2;
    pub const PERMT_RC8: u16 = 3;
    pub const PERMT_ECL: u16 = 4;
    pub const PERMT_ECR: u16 = 5;
    pub const PERMT_RC16: u16 = 6;
    pub const BAR_SYNC: u16 = 0;
    pub const BAR_ARRIVE: u16 = 1;
    pub const BAR_RED_AND: u16 = 2;
    pub const BAR_RED_OR: u16 = 3;
    pub const BAR_RED_POPC: u16 = 4;
    pub const MEMBAR_L: u16 = 1;
    pub const MEMBAR_S: u16 = 2;
    pub const MEMBAR_M: u16 = 3;
    pub const MEMBAR_CTA: u16 = 0 << 2;
    pub const MEMBAR_GL: u16 = 1 << 2;
    pub const MEMBAR_SYS: u16 = 2 << 2;
    pub const ATOM_ADD: u16 = 0;
    pub const ATOM_MIN: u16 = 1;
    pub const ATOM_MAX: u16 = 2;
    pub const ATOM_INC: u16 = 3;
    pub const ATOM_DEC: u16 = 4;
    pub const ATOM_AND: u16 = 5;
    pub const ATOM_OR: u16 = 6;
    pub const ATOM_XOR: u16 = 7;
    pub const ATOM_CAS: u16 = 8;
    pub const ATOM_EXCH: u16 = 9;
    pub const CCTL_IV: u16 = 5;
    pub const CCTL_IVALL: u16 = 6;
    pub const SUST_IGN: u16 = 0;
    pub const SUST_TRAP: u16 = 1;
    pub const SUST_SDCL: u16 = 3;
    pub const SULD_ZERO: u16 = 0;
    pub const SULD_TRAP: u16 = 1;
    pub const SULD_SDCL: u16 = 3;
    pub const PIXLD_COUNT: u16 = 0;
    pub const PIXLD_COVMASK: u16 = 1;
    pub const PIXLD_COVERED: u16 = 2;
    pub const PIXLD_OFFSET: u16 = 3;
    pub const PIXLD_CENT_OFFSET: u16 = 4;
    pub const PIXLD_SAMPLEID: u16 = 5;
    pub const SHFL_IDX: u16 = 0;
    pub const SHFL_UP: u16 = 1;
    pub const SHFL_DOWN: u16 = 2;
    pub const SHFL_BFLY: u16 = 3;
    pub const LOAD_LOCKED: u16 = 1;
    pub const STORE_UNLOCKED: u16 = 2;
    pub const VOTE_ALL: u16 = 0;
    pub const VOTE_ANY: u16 = 1;
    pub const VOTE_UNI: u16 = 2;
    pub const MINMAX_LOW: u16 = 1;
    pub const MINMAX_MED: u16 = 2;
    pub const MINMAX_HIGH: u16 = 3;
    /// Shifts the product by 16 bits.
    pub const XMAD_PSL: u16 = 1 << 0;
    /// Merges the low half of the product with the high half of the second operand.
    pub const XMAD_MRG: u16 = 1 << 1;
    pub const XMAD_CLO: u16 = 1 << 2;
    pub const XMAD_CHI: u16 = 2 << 2;
    pub const XMAD_CSFU: u16 = 3 << 2;
    pub const XMAD_CBCC: u16 = 4 << 2;
    pub const XMAD_CMODE_SHIFT: u32 = 2;
    pub const XMAD_CMODE_MASK: u16 = 7 << XMAD_CMODE_SHIFT;
    pub const XMAD_H1_SHIFT: u32 = 5;
    pub const XMAD_H1_MASK: u16 = 3 << XMAD_H1_SHIFT;

    /// Takes the high half of an operand.
    #[doc(alias = "NV50_IR_SUBOP_XMAD_H1")]
    pub const fn xmad_h1(src: usize) -> u16 {
        1 << (XMAD_H1_SHIFT + src as u32)
    }

    #[doc(alias = "NV50_IR_SUBOP_MEMBAR_DIR")]
    pub const fn membar_dir(sub_op: u16) -> u16 {
        sub_op & 3
    }

    #[doc(alias = "NV50_IR_SUBOP_MEMBAR_SCOPE")]
    pub const fn membar_scope(sub_op: u16) -> u16 {
        sub_op & !3
    }
}

/// Bits of [`Insn::ipa`](crate::Insn::ipa).
pub mod interp {
    pub const MODE_MASK: u8 = 0x3;
    pub const LINEAR: u8 = 0;
    pub const PERSPECTIVE: u8 = 1;
    pub const FLAT: u8 = 2;
    pub const SC: u8 = 3;
    pub const SAMPLE_MASK: u8 = 0xc;
    pub const DEFAULT: u8 = 0 << 2;
    pub const CENTROID: u8 = 1 << 2;
    pub const OFFSET: u8 = 2 << 2;
    pub const SAMPLEID: u8 = 3 << 2;
}

named_enum! {
    #[derive(Default)]
    pub enum DataType {
        #[default]
        None = "none",
        U8 = "u8",
        S8 = "s8",
        U16 = "u16",
        S16 = "s16",
        U32 = "u32",
        S32 = "s32",
        U64 = "u64",
        S64 = "s64",
        F16 = "f16",
        F32 = "f32",
        F64 = "f64",
        B96 = "b96",
        B128 = "b128",
    }
}

impl DataType {
    /// The size in bytes.
    #[doc(alias = "typeSizeof")]
    pub fn size(self) -> u32 {
        match self {
            Self::None => 0,
            Self::U8 | Self::S8 => 1,
            Self::U16 | Self::S16 | Self::F16 => 2,
            Self::U32 | Self::S32 | Self::F32 => 4,
            Self::U64 | Self::S64 | Self::F64 => 8,
            Self::B96 => 12,
            Self::B128 => 16,
        }
    }

    #[doc(alias = "typeSizeofLog2")]
    pub fn size_log2(self) -> u32 {
        match self {
            Self::None | Self::U8 | Self::S8 => 0,
            Self::U16 | Self::S16 | Self::F16 => 1,
            Self::U32 | Self::S32 | Self::F32 => 2,
            Self::U64 | Self::S64 | Self::F64 => 3,
            Self::B96 | Self::B128 => 4,
        }
    }

    /// The unsigned type with this size, [`None`](Self::None) if there is none.
    #[doc(alias = "typeOfSize")]
    pub fn of_size(size: u32) -> Self {
        match size {
            1 => Self::U8,
            2 => Self::U16,
            4 => Self::U32,
            8 => Self::U64,
            12 => Self::B96,
            16 => Self::B128,
            _ => Self::None,
        }
    }

    /// The type with this size, `float` before `signed`.
    #[doc(alias = "typeOfSize")]
    pub fn of_size_and_kind(size: u32, float: bool, signed: bool) -> Self {
        match (size, float, signed) {
            (2, true, _) => Self::F16,
            (4, true, _) => Self::F32,
            (8, true, _) => Self::F64,
            (1, _, true) => Self::S8,
            (2, _, true) => Self::S16,
            (4, _, true) => Self::S32,
            (8, _, true) => Self::S64,
            _ => Self::of_size(size),
        }
    }

    #[doc(alias = "isFloatType")]
    pub fn is_float(self) -> bool {
        matches!(self, Self::F16 | Self::F32 | Self::F64)
    }

    #[doc(alias = "isSignedIntType")]
    pub fn is_signed_int(self) -> bool {
        matches!(self, Self::S8 | Self::S16 | Self::S32 | Self::S64)
    }

    #[doc(alias = "isSignedType")]
    pub fn is_signed(self) -> bool {
        self.is_signed_int() || self.is_float()
    }

    #[doc(alias = "intTypeToSigned")]
    pub fn to_signed(self) -> Self {
        match self {
            Self::U8 => Self::S8,
            Self::U16 => Self::S16,
            Self::U32 => Self::S32,
            Self::U64 => Self::S64,
            other => other,
        }
    }
}

/// The condition of a comparison or of a predicate. Bit 0 stands for less, 1 for equal, 2 for
/// greater and 3 for unordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CondCode(pub u8);

impl CondCode {
    pub const FL: Self = Self(0);
    pub const NEVER: Self = Self::FL;
    pub const LT: Self = Self(1);
    pub const EQ: Self = Self(2);
    pub const NOT_P: Self = Self::EQ;
    pub const LE: Self = Self(3);
    pub const GT: Self = Self(4);
    pub const NE: Self = Self(5);
    pub const P: Self = Self::NE;
    pub const GE: Self = Self(6);
    pub const TR: Self = Self(7);
    pub const ALWAYS: Self = Self::TR;
    pub const U: Self = Self(8);
    pub const LTU: Self = Self(9);
    pub const EQU: Self = Self(10);
    pub const LEU: Self = Self(11);
    pub const GTU: Self = Self(12);
    pub const NEU: Self = Self(13);
    pub const GEU: Self = Self(14);
    pub const NO: Self = Self(0x10);
    pub const NC: Self = Self(0x11);
    pub const NS: Self = Self(0x12);
    pub const NA: Self = Self(0x13);
    pub const A: Self = Self(0x14);
    pub const S: Self = Self(0x15);
    pub const C: Self = Self(0x16);
    pub const O: Self = Self(0x17);

    /// The condition for swapped operands.
    #[doc(alias = "reverseCondCode")]
    pub fn reverse(self) -> Self {
        const REVERSED: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];
        Self(REVERSED[usize::from(self.0 & 7)] | self.0 & !7)
    }

    /// The condition that is true when this one is false.
    #[doc(alias = "inverseCondCode")]
    pub fn inverse(self) -> Self {
        Self(self.0 ^ 7)
    }
}

numbered_enum! {
    /// Nearest, down, to zero and up, and the same with an integer as result.
    #[derive(Default)]
    pub enum RoundMode {
        #[default]
        N,
        M,
        Z,
        P,
        Ni,
        Mi,
        Zi,
        Pi,
    }
}

numbered_enum! {
    #[derive(Default)]
    pub enum CacheMode {
        /// Cached, write back.
        #[default]
        Ca,
        Cg,
        Cs,
        /// Volatile, write through.
        Cv,
    }
}

named_enum! {
    /// Where a value is.
    #[derive(Default)]
    pub enum DataFile {
        #[default]
        Null = "null",
        Gpr = "gpr",
        Predicate = "pred",
        Flags = "flags",
        Address = "addr",
        Immediate = "imm",
        MemoryConst = "const",
        ShaderInput = "in",
        ShaderOutput = "out",
        MemoryBuffer = "buffer",
        MemoryGlobal = "global",
        MemoryShared = "shared",
        MemoryLocal = "local",
        SystemValue = "sv",
    }
}

impl DataFile {
    pub const LAST_REGISTER_FILE: Self = Self::Address;

    /// Constant buffers up to local memory, which also has the inputs and outputs in it.
    #[doc(alias = "isMemoryFile")]
    pub fn is_memory(self) -> bool {
        (Self::MemoryConst..=Self::MemoryLocal).contains(&self)
    }
}

named_enum! {
    #[derive(Default)]
    pub enum TexTarget {
        #[default]
        D1 = "1D",
        D2 = "2D",
        D2Ms = "2D_MS",
        D3 = "3D",
        Cube = "CUBE",
        D1Shadow = "1D_SHADOW",
        D2Shadow = "2D_SHADOW",
        CubeShadow = "CUBE_SHADOW",
        D1Array = "1D_ARRAY",
        D2Array = "2D_ARRAY",
        D2MsArray = "2D_MS_ARRAY",
        CubeArray = "CUBE_ARRAY",
        D1ArrayShadow = "1D_ARRAY_SHADOW",
        D2ArrayShadow = "2D_ARRAY_SHADOW",
        Rect = "RECT",
        RectShadow = "RECT_SHADOW",
        CubeArrayShadow = "CUBE_ARRAY_SHADOW",
        Buffer = "BUFFER",
    }
}

impl TexTarget {
    /// The number of dimensions, 2 for a cube.
    #[doc(alias = "getDim")]
    pub fn dim(self) -> usize {
        match self {
            Self::D1 | Self::D1Shadow | Self::D1Array | Self::D1ArrayShadow | Self::Buffer => 1,
            Self::D3 => 3,
            _ => 2,
        }
    }

    /// The number of coordinates, with the layer and the sample.
    #[doc(alias = "getArgCount")]
    pub fn arg_count(self) -> usize {
        self.dim()
            + usize::from(self.is_cube())
            + usize::from(self.is_array())
            + usize::from(self.is_ms())
    }

    pub fn is_array(self) -> bool {
        matches!(
            self,
            Self::D1Array
                | Self::D2Array
                | Self::D2MsArray
                | Self::CubeArray
                | Self::D1ArrayShadow
                | Self::D2ArrayShadow
                | Self::CubeArrayShadow
        )
    }

    pub fn is_cube(self) -> bool {
        matches!(
            self,
            Self::Cube | Self::CubeShadow | Self::CubeArray | Self::CubeArrayShadow
        )
    }

    pub fn is_shadow(self) -> bool {
        matches!(
            self,
            Self::D1Shadow
                | Self::D2Shadow
                | Self::CubeShadow
                | Self::D1ArrayShadow
                | Self::D2ArrayShadow
                | Self::RectShadow
                | Self::CubeArrayShadow
        )
    }

    pub fn is_ms(self) -> bool {
        matches!(self, Self::D2Ms | Self::D2MsArray)
    }

    /// The same target without samples.
    #[doc(alias = "clearMS")]
    pub fn without_ms(self) -> Self {
        match self {
            Self::D2Ms => Self::D2,
            Self::D2MsArray => Self::D2Array,
            other => other,
        }
    }
}

numbered_enum! {
    pub enum ImgType { Uint, Sint, Unorm, Snorm, Float }
}

named_enum! {
    #[derive(Default)]
    pub enum ImgFormat {
        #[default]
        None = "NONE",
        Rgba32F = "RGBA32F",
        Rgba16F = "RGBA16F",
        Rg32F = "RG32F",
        Rg16F = "RG16F",
        R11G11B10F = "R11G11B10F",
        R32F = "R32F",
        R16F = "R16F",
        Rgba32Ui = "RGBA32UI",
        Rgba16Ui = "RGBA16UI",
        Rgb10A2Ui = "RGB10A2UI",
        Rgba8Ui = "RGBA8UI",
        Rg32Ui = "RG32UI",
        Rg16Ui = "RG16UI",
        Rg8Ui = "RG8UI",
        R32Ui = "R32UI",
        R16Ui = "R16UI",
        R8Ui = "R8UI",
        Rgba32I = "RGBA32I",
        Rgba16I = "RGBA16I",
        Rgba8I = "RGBA8I",
        Rg32I = "RG32I",
        Rg16I = "RG16I",
        Rg8I = "RG8I",
        R32I = "R32I",
        R16I = "R16I",
        R8I = "R8I",
        Rgba16 = "RGBA16",
        Rgb10A2 = "RGB10A2",
        Rgba8 = "RGBA8",
        Rg16 = "RG16",
        Rg8 = "RG8",
        R16 = "R16",
        R8 = "R8",
        Rgba16Snorm = "RGBA16_SNORM",
        Rgba8Snorm = "RGBA8_SNORM",
        Rg16Snorm = "RG16_SNORM",
        Rg8Snorm = "RG8_SNORM",
        R16Snorm = "R16_SNORM",
        R8Snorm = "R8_SNORM",
        Bgra8 = "BGRA8",
    }
}

impl ImgFormat {
    /// The size of each component in bits, 0 for those that the format does not have.
    pub fn bits(self) -> [u8; 4] {
        match self {
            Self::None => [0; 4],
            Self::Rgba32F | Self::Rgba32Ui | Self::Rgba32I => [32; 4],
            Self::Rgba16F | Self::Rgba16Ui | Self::Rgba16I | Self::Rgba16 | Self::Rgba16Snorm => {
                [16; 4]
            }
            Self::Rgba8Ui | Self::Rgba8I | Self::Rgba8 | Self::Rgba8Snorm | Self::Bgra8 => [8; 4],
            Self::Rgb10A2Ui | Self::Rgb10A2 => [10, 10, 10, 2],
            Self::R11G11B10F => [11, 11, 10, 0],
            Self::Rg32F | Self::Rg32Ui | Self::Rg32I => [32, 32, 0, 0],
            Self::Rg16F | Self::Rg16Ui | Self::Rg16I | Self::Rg16 | Self::Rg16Snorm => {
                [16, 16, 0, 0]
            }
            Self::Rg8Ui | Self::Rg8I | Self::Rg8 | Self::Rg8Snorm => [8, 8, 0, 0],
            Self::R32F | Self::R32Ui | Self::R32I => [32, 0, 0, 0],
            Self::R16F | Self::R16Ui | Self::R16I | Self::R16 | Self::R16Snorm => [16, 0, 0, 0],
            Self::R8Ui | Self::R8I | Self::R8 | Self::R8Snorm => [8, 0, 0, 0],
        }
    }

    pub fn components(self) -> usize {
        self.bits().iter().filter(|&&bits| bits != 0).count()
    }

    pub fn ty(self) -> ImgType {
        match self {
            Self::Rgba32F
            | Self::Rgba16F
            | Self::Rg32F
            | Self::Rg16F
            | Self::R11G11B10F
            | Self::R32F
            | Self::R16F => ImgType::Float,
            Self::None
            | Self::Rgba32Ui
            | Self::Rgba16Ui
            | Self::Rgb10A2Ui
            | Self::Rgba8Ui
            | Self::Rg32Ui
            | Self::Rg16Ui
            | Self::Rg8Ui
            | Self::R32Ui
            | Self::R16Ui
            | Self::R8Ui => ImgType::Uint,
            Self::Rgba32I
            | Self::Rgba16I
            | Self::Rgba8I
            | Self::Rg32I
            | Self::Rg16I
            | Self::Rg8I
            | Self::R32I
            | Self::R16I
            | Self::R8I => ImgType::Sint,
            Self::Rgba16
            | Self::Rgb10A2
            | Self::Rgba8
            | Self::Rg16
            | Self::Rg8
            | Self::R16
            | Self::R8
            | Self::Bgra8 => ImgType::Unorm,
            Self::Rgba16Snorm
            | Self::Rgba8Snorm
            | Self::Rg16Snorm
            | Self::Rg8Snorm
            | Self::R16Snorm
            | Self::R8Snorm => ImgType::Snorm,
        }
    }
}

numbered_enum! {
    /// Values that the hardware gives to a shader.
    #[doc(alias = "SVSemantic")]
    pub enum SysVal {
        Position,
        VertexId,
        InstanceId,
        InvocationId,
        PrimitiveId,
        VertexCount,
        Layer,
        ViewportIndex,
        ViewportMask,
        YDir,
        Face,
        PointSize,
        PointCoord,
        ClipDistance,
        SampleIndex,
        SamplePos,
        SampleMask,
        TessOuter,
        TessInner,
        TessCoord,
        Tid,
        CombinedTid,
        CtaId,
        NTid,
        GridId,
        NCtaId,
        LaneId,
        PhysId,
        NPhysId,
        Clock,
        LBase,
        SBase,
        VertexStride,
        InvocationInfo,
        ThreadKill,
        BaseVertex,
        BaseInstance,
        DrawId,
        WorkDim,
        LaneMaskEq,
        LaneMaskLt,
        LaneMaskLe,
        LaneMaskGt,
        LaneMaskGe,
        Undefined,
    }
}

numbered_enum! {
    #[derive(Default)]
    pub enum TexQuery {
        #[default]
        Dims,
        Type,
        SamplePosition,
        Filter,
        Lod,
        Wrap,
        BorderColour,
    }
}

/// Changes to an operand that an instruction makes without another instruction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifier(pub u8);

impl Modifier {
    pub const NONE: Self = Self(0);
    pub const ABS: Self = Self(1 << 0);
    pub const NEG: Self = Self(1 << 1);
    pub const SAT: Self = Self(1 << 2);
    pub const NOT: Self = Self(1 << 3);
    pub const NEG_ABS: Self = Self(Self::NEG.0 | Self::ABS.0);

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    pub fn has_neg(self) -> bool {
        self.0 & Self::NEG.0 != 0
    }

    pub fn has_abs(self) -> bool {
        self.0 & Self::ABS.0 != 0
    }

    pub fn has_sat(self) -> bool {
        self.0 & Self::SAT.0 != 0
    }

    pub fn has_not(self) -> bool {
        self.0 & Self::NOT.0 != 0
    }

    /// The operation that does the same.
    #[doc(alias = "getOp")]
    pub fn op(self) -> Op {
        match self {
            Self::NONE => Op::Mov,
            Self::ABS => Op::Abs,
            Self::NEG => Op::Neg,
            Self::SAT => Op::Sat,
            Self::NOT => Op::Not,
            _ => Op::Cvt,
        }
    }

    #[doc(alias = "applyTo")]
    #[expect(clippy::manual_clamp)]
    pub fn apply_to(self, imm: &mut Storage) {
        if self.is_none() {
            return;
        }
        match imm.ty {
            DataType::F32 => {
                let mut value = imm.f32();
                if self.has_abs() {
                    value = value.abs();
                }
                if self.has_neg() {
                    value = -value;
                }
                if self.has_sat() {
                    // Unlike `clamp`, this keeps the sign of a negative zero, as the original does.
                    if value < 0.0 {
                        value = 0.0;
                    } else if value > 1.0 {
                        value = 1.0;
                    }
                }
                imm.set_f32(value);
            }
            DataType::F64 => {
                let mut value = imm.f64();
                if self.has_abs() {
                    value = value.abs();
                }
                if self.has_neg() {
                    value = -value;
                }
                if self.has_sat() {
                    if value < 0.0 {
                        value = 0.0;
                    } else if value > 1.0 {
                        value = 1.0;
                    }
                }
                imm.set_f64(value);
            }
            DataType::S8
            | DataType::S16
            | DataType::S32
            | DataType::U8
            | DataType::U16
            | DataType::U32 => {
                let mut value = imm.s32();
                if self.has_abs() {
                    value = value.wrapping_abs();
                }
                if self.has_neg() {
                    value = value.wrapping_neg();
                }
                if self.has_not() {
                    value = !value;
                }
                imm.set_u32(value as u32);
            }
            _ => imm.set_u64(0),
        }
    }
}

impl From<Op> for Modifier {
    fn from(op: Op) -> Self {
        match op {
            Op::Neg => Self::NEG,
            Op::Abs => Self::ABS,
            Op::Sat => Self::SAT,
            Op::Not => Self::NOT,
            _ => Self::NONE,
        }
    }
}

/// `a * b` is `a` applied to the result of `b`.
impl Mul for Modifier {
    type Output = Self;

    fn mul(self, inner: Self) -> Self {
        let mut other = inner.0;
        if self.has_abs() {
            other &= !Self::NEG.0;
        }
        let toggled = (self.0 ^ other) & (Self::NOT.0 | Self::NEG.0);
        let kept = (self.0 | inner.0) & (Self::ABS.0 | Self::SAT.0);
        Self(toggled | kept)
    }
}

impl MulAssign for Modifier {
    fn mul_assign(&mut self, inner: Self) {
        *self = *self * inner;
    }
}

impl BitAnd for Modifier {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl BitOr for Modifier {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitXor for Modifier {
    type Output = Self;

    fn bitxor(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }
}
