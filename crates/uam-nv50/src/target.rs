// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_types::Stage;

use crate::{DataFile, DataType, InsnId, Modifier, Op, Program, SysVal, ValueId, sub_op};

/// What the operands of an operation may be. Bit `n` stands for operand `n`.
#[derive(Default)]
struct Props {
    neg: u8,
    abs: u8,
    not: u8,
    /// The result may be limited to 0 to 1.
    sat: bool,
    /// The operand may be in a constant buffer.
    constant: u8,
    imm: u8,
    /// An immediate may have all 32 bits.
    wide_imm: bool,
}

impl Props {
    const fn new(neg: u8, abs: u8, not: u8, sat: bool, constant: u8, imm: u8) -> Self {
        Self {
            neg,
            abs,
            not,
            sat,
            constant,
            imm: imm & 7,
            wide_imm: imm & 8 != 0,
        }
    }
}

impl Op {
    fn props(self) -> Props {
        let props = Props::new;
        match self {
            Self::Add => props(3, 3, 0, true, 2, 2 | 8),
            Self::Sub => props(3, 3, 0, false, 2, 2 | 8),
            Self::Mul => props(3, 0, 0, true, 2, 2 | 8),
            Self::Max | Self::Min => props(3, 3, 0, false, 2, 2),
            Self::Mad | Self::Fma => props(7, 0, 0, true, 6, 2),
            Self::Shladd => props(5, 0, 0, false, 4, 6),
            Self::Madsp => props(0, 0, 0, false, 6, 2),
            Self::Abs => props(0, 0, 0, false, 1, 0),
            Self::Neg => props(0, 1, 0, false, 1, 0),
            Self::Cvt | Self::Ceil | Self::Floor | Self::Trunc => props(1, 1, 0, true, 1, 0),
            Self::And | Self::Or | Self::Xor => props(0, 0, 3, false, 2, 2 | 8),
            Self::Shl | Self::Shr => props(0, 0, 0, false, 2, 2),
            Self::Set | Self::SetAnd | Self::SetOr | Self::SetXor => props(3, 3, 0, false, 2, 2),
            Self::Slct => props(4, 0, 0, false, 6, 2),
            Self::Preex2 | Self::Presin => props(1, 1, 0, false, 1, 1),
            Self::Cos | Self::Sin | Self::Ex2 | Self::Lg2 | Self::Rcp | Self::Rsq | Self::Sqrt => {
                props(1, 1, 0, true, 0, 0)
            }
            Self::Dfdx | Self::Dfdy => props(1, 0, 0, false, 0, 0),
            Self::Call => props(0, 0, 0, false, 1, 0),
            Self::Popcnt => props(0, 0, 3, false, 2, 2),
            Self::Insbf | Self::Permt | Self::Xmad => props(0, 0, 0, false, 6, 2),
            Self::Extbf => props(0, 0, 0, false, 2, 2),
            Self::Bfind => props(0, 0, 1, false, 1, 1),
            Self::Linterp | Self::Pinterp => props(0, 0, 0, true, 0, 0),
            Self::Suldb | Self::Suldp => props(0, 0, 0, false, 0, 2),
            Self::Sustb | Self::Sustp | Self::Suredb | Self::Suredp => props(0, 0, 0, false, 0, 4),
            _ => Props::default(),
        }
    }

    /// Whether the first two operands may be swapped, for a comparison with another condition.
    #[doc(alias = "getOpInfo")]
    pub fn is_commutative(self) -> bool {
        matches!(
            self,
            Self::Add
                | Self::Mul
                | Self::Mad
                | Self::Fma
                | Self::And
                | Self::Or
                | Self::Xor
                | Self::Max
                | Self::Min
                | Self::SetAnd
                | Self::SetOr
                | Self::SetXor
                | Self::Set
                | Self::Selp
                | Self::Slct
        )
    }

    /// Whether the hardware has the operation for this type of the result.
    #[doc(alias = "isOpSupported")]
    pub fn is_supported(self, ty: DataType) -> bool {
        match self {
            Self::Sad | Self::Pow | Self::Div | Self::Mod => false,
            Self::Sqrt => ty != DataType::F64,
            Self::Xmad => !ty.is_float(),
            _ => true,
        }
    }

    /// The exponent if the instruction can also multiply with `factor`, a power of two.
    #[doc(alias = "isPostMultiplySupported")]
    pub fn post_multiply(self, factor: f32) -> Option<i8> {
        if self != Self::Mul {
            return None;
        }
        let factor = factor.abs();
        let exponent = factor.log2() as i32;
        ((-3..=3).contains(&exponent) && factor == 2f32.powi(exponent)).then_some(exponent as i8)
    }
}

impl DataFile {
    /// The file that the hardware has for this one.
    #[doc(alias = "nativeFile")]
    pub fn native(self) -> Self {
        if self == Self::Address {
            Self::Gpr
        } else {
            self
        }
    }

    /// The logarithm of the size of a unit in bytes.
    #[doc(alias = "getFileUnit")]
    pub fn unit(self) -> u32 {
        if matches!(self, Self::Gpr | Self::Address | Self::SystemValue) {
            2
        } else {
            0
        }
    }

    /// Whether an instruction can access this file with the type.
    #[doc(alias = "isAccessSupported")]
    pub fn is_access_supported(self, ty: DataType) -> bool {
        match ty {
            DataType::None => false,
            _ if self == Self::MemoryConst => ty.size() <= 4,
            _ => ty != DataType::B96,
        }
    }
}

impl SysVal {
    /// The address among the inputs or outputs, or in the constant buffer of the driver. `None` if
    /// the value has another source.
    #[doc(alias = "getSVAddress")]
    pub fn address(self, file: DataFile, index: i32) -> Option<u32> {
        let at = |base: u32| Some(base.wrapping_add_signed(index.wrapping_mul(4)));
        match self {
            Self::Position => at(0x070),
            Self::InstanceId => Some(0x2f8),
            Self::VertexId => Some(0x2fc),
            Self::PrimitiveId if file == DataFile::ShaderInput => Some(0x060),
            Self::PrimitiveId => Some(0x040),
            Self::Layer => Some(0x064),
            Self::ViewportIndex => Some(0x068),
            Self::PointSize => Some(0x06c),
            Self::ClipDistance => at(0x2c0),
            Self::PointCoord => at(0x2e0),
            Self::Face => Some(0x3fc),
            Self::TessOuter => at(0x000),
            Self::TessInner => at(0x010),
            Self::TessCoord => at(0x2f0),
            Self::NTid => at(0x00),
            Self::NCtaId => at(0x0c),
            Self::GridId => Some(0x18),
            Self::WorkDim => Some(0x1c),
            Self::SampleIndex
            | Self::SamplePos
            | Self::SampleMask
            | Self::BaseVertex
            | Self::BaseInstance
            | Self::DrawId => Some(0),
            _ => None,
        }
    }
}

/// What the hardware is able to do.
impl Program {
    /// Sets the number of threads, which limits the number of registers.
    pub fn parse_driver_info(&mut self) {
        self.threads = match self.stage {
            Stage::Compute => {
                let threads = self.driver.compute.num_threads.map(u32::from);
                let threads = threads.into_iter().fold(1, u32::wrapping_mul);
                if threads == 0 { 1024 } else { threads }
            }
            _ => 32,
        };
    }

    /// The number of registers or bytes in a file.
    #[doc(alias = "getFileSize")]
    pub fn file_size(&self, file: DataFile) -> u32 {
        match file {
            DataFile::Null | DataFile::Address | DataFile::Immediate => 0,
            DataFile::Gpr => (65536 / self.threads.max(1)).min(255),
            DataFile::Predicate => 7,
            DataFile::Flags => 1,
            DataFile::MemoryConst => 65536,
            DataFile::ShaderInput | DataFile::ShaderOutput => 0x400,
            DataFile::MemoryBuffer | DataFile::MemoryGlobal => u32::MAX,
            DataFile::MemoryShared => 16 << 10,
            DataFile::MemoryLocal => 48 << 10,
            DataFile::SystemValue => 32,
        }
    }

    /// Whether operand `s` can be what `load` reads, so that the register in between is not needed.
    pub fn insn_can_load(&self, insn: InsnId, s: usize, load: InsnId) -> bool {
        let i = &self[insn];
        let Some(from) = self[load].src(0) else {
            return false;
        };
        let reg = &self[from].reg;
        if reg.file == DataFile::Immediate && reg.u64() == 0 {
            return !i.is_pseudo()
                && !i.op.is_tex_insn()
                && i.op != Op::Export
                && i.op != Op::Store;
        }
        if s >= i.op.num_src().into() {
            return false;
        }
        let props = i.op.props();
        let allowed = match reg.file {
            DataFile::Gpr => true,
            DataFile::MemoryConst => props.constant >> s & 1 != 0,
            DataFile::Immediate => props.imm >> s & 1 != 0,
            _ => false,
        };
        if !allowed || self[load].src_ref(0).is_indirect(0) {
            return false;
        }
        if matches!(i.op, Op::Shl | Op::Shr)
            && i.s_type.size() == 8
            && reg.file == DataFile::MemoryConst
        {
            return false;
        }
        if i.op == Op::Xmad {
            let impossible = match reg.file {
                DataFile::MemoryConst => {
                    i.sub_op & sub_op::XMAD_CMODE_MASK == sub_op::XMAD_CBCC
                        || s == 2 && i.sub_op & (sub_op::XMAD_PSL | sub_op::XMAD_MRG) != 0
                }
                DataFile::Immediate => s < 2 && i.sub_op & sub_op::xmad_h1(s) != 0,
                _ => false,
            };
            if impossible {
                return false;
            }
        }
        for (k, src) in i.src_values().enumerate() {
            let other = &self[src].reg;
            match other.file {
                DataFile::Immediate => {
                    let shift = k == 2 && i.op == Op::Suclamp || k == 1 && i.op == Op::Shladd;
                    if !shift && other.u64() != 0 {
                        return false;
                    }
                }
                DataFile::Gpr | DataFile::Predicate | DataFile::Flags => {}
                _ => return false,
            }
        }
        if reg.file != DataFile::Immediate {
            return true;
        }
        if props.wide_imm && i.s_type.size() <= 4 {
            return !(i.op == Op::Add
                && i.s_type == DataType::F32
                && i.saturate
                && reg.u32() & 0xfff != 0);
        }
        match i.s_type {
            DataType::F64 => reg.u64() & 0x0000_0fff_ffff_ffff == 0,
            DataType::F32 => reg.u32() & 0xfff == 0,
            DataType::S32 | DataType::U32 => {
                (-0x80000..=0x7ffff).contains(&reg.s32())
                    && !(i.op == Op::Xmad && reg.u32() > 0xffff)
            }
            DataType::U8 | DataType::S8 | DataType::U16 | DataType::S16 | DataType::F16 => true,
            _ => false,
        }
    }

    /// Whether `offset` can be added to the address of an operand.
    pub fn insn_can_load_offset(&self, insn: InsnId, s: usize, offset: i32) -> bool {
        let Some(value) = self[insn].src(s) else {
            return false;
        };
        let reg = &self[value].reg;
        reg.file != DataFile::MemoryConst
            || self[insn].op == Op::Load && self[insn].sub_op == sub_op::LDC_IS
            || (-0x8000..0x8000).contains(&offset.wrapping_add(reg.offset()))
    }

    /// Whether operand `s` can have the modifiers.
    pub fn is_mod_supported(&self, insn: InsnId, s: usize, mods: Modifier) -> bool {
        let i = &self[insn];
        let neg = |s: usize| i.srcs.get(s).is_some_and(|src| src.mods.has_neg());
        if !i.d_type.is_float() {
            match i.op {
                Op::Abs
                | Op::Neg
                | Op::Cvt
                | Op::Ceil
                | Op::Floor
                | Op::Trunc
                | Op::And
                | Op::Or
                | Op::Xor
                | Op::Popcnt
                | Op::Bfind
                | Op::Xmad => {}
                Op::Set if i.s_type == DataType::F32 => {}
                Op::Add if !mods.has_abs() && !neg(usize::from(s == 0)) => {}
                Op::Sub if s == 0 => return !neg(1),
                Op::Sub => {}
                Op::Shladd if s != 1 && !neg(if s == 0 { 2 } else { 0 }) => {}
                _ => return false,
            }
        }
        if s >= i.op.num_src().into() || s >= 3 {
            return false;
        }
        let props = i.op.props();
        let mut allowed = Modifier::NONE;
        for (bits, modifier) in [
            (props.neg, Modifier::NEG),
            (props.abs, Modifier::ABS),
            (props.not, Modifier::NOT),
        ] {
            if bits >> s & 1 != 0 {
                allowed = allowed | modifier;
            }
        }
        mods & allowed == mods
    }

    /// Whether the instruction can limit its result to 0 to 1.
    pub fn is_sat_supported(&self, insn: InsnId) -> bool {
        let i = &self[insn];
        if i.op == Op::Cvt {
            return true;
        }
        if !i.op.props().sat {
            return false;
        }
        if i.d_type == DataType::U32 {
            return matches!(i.op, Op::Add | Op::Mad);
        }
        if i.op == Op::Add && i.s_type == DataType::F32 {
            let imm = i.src(1).map(|src| &self[src]).filter(|src| src.is_imm());
            if imm.is_some_and(|imm| imm.reg.u32() & 0xfff != 0) {
                return false;
            }
        }
        i.d_type == DataType::F32
    }

    /// Whether the instruction can get a predicate.
    #[doc(alias = "mayPredicate")]
    pub fn may_predicate(&self, insn: InsnId) -> bool {
        let i = &self[insn];
        i.predicate().is_none()
            && !i.is_pseudo()
            && !matches!(
                i.op,
                Op::Call
                    | Op::Preret
                    | Op::Quadon
                    | Op::Quadpop
                    | Op::Joinat
                    | Op::Prebreak
                    | Op::Precont
                    | Op::Brkpt
            )
    }

    /// Whether an instruction converts to or from a predicate, which the units for arithmetic do.
    pub fn is_predicate_conversion(&self, insn: InsnId) -> bool {
        self[insn].op == Op::Cvt
            && (self.def_file(insn, 0) == DataFile::Predicate
                || self.src_file(insn, 0) == DataFile::Predicate)
    }

    /// Whether the instruction runs in the units for arithmetic and logic.
    #[doc(alias = "getDualIssueClass")]
    fn is_alu(&self, insn: InsnId) -> bool {
        match self[insn].op {
            Op::Cvt => self.is_predicate_conversion(insn),
            Op::Bra
            | Op::Call
            | Op::Ret
            | Op::Cont
            | Op::Break
            | Op::Preret
            | Op::Precont
            | Op::Prebreak
            | Op::Joinat
            | Op::Join
            | Op::Exit
            | Op::Vfetch
            | Op::Pfetch
            | Op::Afetch
            | Op::Export
            | Op::Linterp
            | Op::Pinterp
            | Op::Load
            | Op::Store
            | Op::Atom
            | Op::Tex
            | Op::Txb
            | Op::Txl
            | Op::Txf
            | Op::Txq
            | Op::Txd
            | Op::Txg
            | Op::Txlq
            | Op::Suldb
            | Op::Suldp
            | Op::Sustb
            | Op::Sustp
            | Op::Suredb
            | Op::Suredp
            | Op::Pixld
            | Op::Abs
            | Op::Neg
            | Op::Sat
            | Op::Ceil
            | Op::Floor
            | Op::Trunc
            | Op::Rcp
            | Op::Rsq
            | Op::Lg2
            | Op::Sin
            | Op::Cos
            | Op::Ex2
            | Op::Sqrt
            | Op::Discard
            | Op::Membar
            | Op::Emit
            | Op::Restart
            | Op::Texbar
            | Op::Rdsv
            | Op::Quadon
            | Op::Quadpop
            | Op::Bar
            | Op::Cctl
            | Op::Shfl => false,
            _ => true,
        }
    }

    /// Whether `b`, which follows `a`, can start in the same cycle.
    #[doc(alias = "canDualIssue")]
    pub fn can_dual_issue(&self, a: InsnId, b: InsnId) -> bool {
        self.can_commute_def_def(a, b)
            && self.can_commute_def_src(a, b)
            && self.is_alu(a)
            && !self.is_alu(b)
    }

    /// The address of a system value. See [`SysVal::address`].
    pub fn sv_address(&self, file: DataFile, symbol: ValueId) -> Option<u32> {
        let (sv, index) = self[symbol].reg.sv();
        sv.address(file, index)
    }
}
