// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.

use crate::Opcode;

/// How the components of the result depend on the components of the operands.
#[doc(alias = "tgsi_output_mode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputMode {
    None,
    Componentwise,
    Replicate,
    ChanDependent,
    Other,
}

#[doc(alias = "tgsi_opcode_info")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub num_dst: u8,
    pub num_src: u8,
    pub is_tex: bool,
    pub is_store: bool,
    pub is_branch: bool,
    pub pre_dedent: bool,
    pub post_indent: bool,
    pub output_mode: OutputMode,
}

impl Info {
    pub(crate) fn new(num_dst: u8, num_src: u8, output_mode: OutputMode) -> Self {
        Self {
            num_dst,
            num_src,
            is_tex: false,
            is_store: false,
            is_branch: false,
            pre_dedent: false,
            post_indent: false,
            output_mode,
        }
    }
}

#[doc(alias = "tgsi_opcode_type")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Untyped,
    Void,
    Unsigned,
    Signed,
    Float,
    Double,
    Unsigned64,
    Signed64,
}

impl ValueType {
    #[doc(alias = "tgsi_type_is_64bit")]
    pub fn is_64bit(self) -> bool {
        matches!(self, Self::Double | Self::Unsigned64 | Self::Signed64)
    }
}

impl Opcode {
    #[doc(alias = "tgsi_opcode_infer_type")]
    fn infer_type(self) -> ValueType {
        match self {
            Self::Mov | Self::Ucmp => ValueType::Untyped,
            Self::Not
            | Self::Shl
            | Self::And
            | Self::Or
            | Self::Xor
            | Self::Txq
            | Self::Txqs
            | Self::F2u
            | Self::Udiv
            | Self::Umad
            | Self::Umax
            | Self::Umin
            | Self::Umod
            | Self::Umul
            | Self::Useq
            | Self::Usge
            | Self::Ushr
            | Self::Uslt
            | Self::Usne
            | Self::Sviewinfo
            | Self::UmulHi
            | Self::Ubfe
            | Self::Bfi
            | Self::Brev
            | Self::Img2hnd
            | Self::Samp2hnd => ValueType::Unsigned,
            Self::Arl
            | Self::Arr
            | Self::Mod
            | Self::F2i
            | Self::Fseq
            | Self::Fsge
            | Self::Fslt
            | Self::Fsne
            | Self::Idiv
            | Self::Imax
            | Self::Imin
            | Self::Ineg
            | Self::Isge
            | Self::Ishr
            | Self::Islt
            | Self::Uadd
            | Self::Uarl
            | Self::Iabs
            | Self::Issg
            | Self::ImulHi
            | Self::Ibfe
            | Self::Imsb
            | Self::Dseq
            | Self::Dsge
            | Self::Dslt
            | Self::Dsne
            | Self::U64seq
            | Self::U64sne
            | Self::U64slt
            | Self::U64sge
            | Self::I64slt
            | Self::I64sge
            | Self::Lsb
            | Self::Popc
            | Self::Umsb => ValueType::Signed,
            Self::Dadd
            | Self::Dabs
            | Self::Dfma
            | Self::Dneg
            | Self::Dmul
            | Self::Dmax
            | Self::Ddiv
            | Self::Dmin
            | Self::Drcp
            | Self::Dsqrt
            | Self::Dmad
            | Self::Dldexp
            | Self::Dfracexp
            | Self::Dfrac
            | Self::Drsq
            | Self::Dtrunc
            | Self::Dceil
            | Self::Dflr
            | Self::Dround
            | Self::Dssg
            | Self::F2d
            | Self::I2d
            | Self::U2d
            | Self::U642d
            | Self::I642d => ValueType::Double,
            Self::U64max
            | Self::U64min
            | Self::U64add
            | Self::U64mul
            | Self::U64div
            | Self::U64mod
            | Self::U64shl
            | Self::U64shr
            | Self::F2u64
            | Self::D2u64 => ValueType::Unsigned64,
            Self::I64max
            | Self::I64min
            | Self::I64abs
            | Self::I64ssg
            | Self::I64neg
            | Self::I64shr
            | Self::I64div
            | Self::I64mod
            | Self::F2i64
            | Self::U2i64
            | Self::I2i64
            | Self::D2i64 => ValueType::Signed64,
            _ => ValueType::Float,
        }
    }

    /// The type of the numbers in an operand.
    #[doc(alias = "tgsi_opcode_infer_src_type")]
    pub fn src_type(self, src: usize) -> ValueType {
        if src == 1 && matches!(self, Self::Dldexp | Self::Ldexp) {
            return ValueType::Signed;
        }
        match self {
            Self::Uif
            | Self::Txf
            | Self::TxfLz
            | Self::U2f
            | Self::U2d
            | Self::Uadd
            | Self::Switch
            | Self::Case
            | Self::SampleI
            | Self::SampleIMs
            | Self::UmulHi
            | Self::Up2h
            | Self::U2i64
            | Self::Membar
            | Self::Umsb => ValueType::Unsigned,
            Self::ImulHi | Self::I2f | Self::I2d | Self::I2i64 => ValueType::Signed,
            Self::Arl
            | Self::Arr
            | Self::F2d
            | Self::F2i
            | Self::F2u
            | Self::Fseq
            | Self::Fsge
            | Self::Fslt
            | Self::Fsne
            | Self::Ucmp
            | Self::F2u64
            | Self::F2i64 => ValueType::Float,
            Self::D2f
            | Self::D2u
            | Self::D2i
            | Self::Dseq
            | Self::Dsge
            | Self::Dslt
            | Self::Dsne
            | Self::D2u64
            | Self::D2i64 => ValueType::Double,
            Self::U64seq
            | Self::U64sne
            | Self::U64slt
            | Self::U64sge
            | Self::U642f
            | Self::U642d => ValueType::Unsigned64,
            Self::I64slt | Self::I64sge | Self::I642f | Self::I642d => ValueType::Signed64,
            _ => self.infer_type(),
        }
    }

    /// The type of the numbers in a result.
    #[doc(alias = "tgsi_opcode_infer_dst_type")]
    pub fn dst_type(self, dst: usize) -> ValueType {
        if dst == 1 && self == Self::Dfracexp {
            return ValueType::Signed;
        }
        self.infer_type()
    }
}
