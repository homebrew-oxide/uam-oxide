// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::fmt;

use crate::{CondCode, DataFile, DataType, InsnId, Interval, SysVal};

/// The number of a value. Registers and everything else (memory and immediates) are counted
/// separately. Prints as `%3` or `&3`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(u32);

impl ValueId {
    const RVALUE: u32 = 1 << 31;

    pub const fn lvalue(number: u32) -> Self {
        Self(number)
    }

    pub const fn rvalue(number: u32) -> Self {
        Self(number | Self::RVALUE)
    }

    /// Whether the value was made for a register file.
    pub const fn is_lvalue(self) -> bool {
        self.0 & Self::RVALUE == 0
    }

    /// The number among the registers or among the other values.
    #[doc(alias = "id")]
    pub const fn number(self) -> u32 {
        self.0 & !Self::RVALUE
    }
}

impl fmt::Display for ValueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}",
            if self.is_lvalue() { '%' } else { '&' },
            self.number()
        )
    }
}

impl fmt::Debug for ValueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Where a value is and, for an immediate, what it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    pub file: DataFile,
    /// The number of the constant buffer.
    pub file_index: i8,
    /// In bytes.
    pub size: u8,
    #[doc(alias = "type")]
    pub ty: DataType,
    /// The original has a union of all kinds of numbers here. A setter for 32 bits leaves the
    /// upper half as it is.
    pub data: u64,
}

impl Storage {
    pub fn u64(&self) -> u64 {
        self.data
    }

    pub fn s64(&self) -> i64 {
        self.data as i64
    }

    pub fn u32(&self) -> u32 {
        self.data as u32
    }

    pub fn s32(&self) -> i32 {
        self.data as i32
    }

    pub fn u16(&self) -> u16 {
        self.data as u16
    }

    pub fn s16(&self) -> i16 {
        self.data as i16
    }

    pub fn u8(&self) -> u8 {
        self.data as u8
    }

    pub fn s8(&self) -> i8 {
        self.data as i8
    }

    pub fn f32(&self) -> f32 {
        f32::from_bits(self.u32())
    }

    pub fn f64(&self) -> f64 {
        f64::from_bits(self.data)
    }

    /// The offset in memory.
    pub fn offset(&self) -> i32 {
        self.s32()
    }

    /// The number of the register, -1 before the register allocation.
    pub fn id(&self) -> i32 {
        self.s32()
    }

    /// The system value and its component.
    pub fn sv(&self) -> (SysVal, i32) {
        (
            SysVal::from_number(self.u32()).unwrap_or(SysVal::Undefined),
            (self.data >> 32) as i32,
        )
    }

    pub fn set_u64(&mut self, value: u64) {
        self.data = value;
    }

    pub fn set_u32(&mut self, value: u32) {
        self.data = self.data & !u64::from(u32::MAX) | u64::from(value);
    }

    pub fn set_f32(&mut self, value: f32) {
        self.set_u32(value.to_bits());
    }

    pub fn set_f64(&mut self, value: f64) {
        self.data = value.to_bits();
    }

    pub fn set_offset(&mut self, offset: i32) {
        self.set_u32(offset as u32);
    }

    pub fn set_id(&mut self, id: i32) {
        self.set_u32(id as u32);
    }

    pub fn set_sv(&mut self, sv: SysVal, index: u32) {
        self.data = u64::from(index) << 32 | sv as u64;
    }

    /// Copies the number, but not the place and the type.
    pub fn set_data(&mut self, from: &Self) {
        self.data = from.data;
    }

    /// Whether an immediate has this value.
    pub fn is_integer(&self, value: i32) -> bool {
        match self.ty {
            DataType::S8 => i32::from(self.s8()) == value,
            DataType::U8 => i32::from(self.u8()) == value,
            DataType::S16 => i32::from(self.s16()) == value,
            DataType::U16 => i32::from(self.u16()) == value,
            DataType::S32 | DataType::U32 => self.s32() == value,
            DataType::S64 | DataType::U64 => self.s64() == i64::from(value),
            DataType::F32 => self.f32() == value as f32,
            DataType::F64 => self.f64() == f64::from(value),
            _ => false,
        }
    }

    pub fn is_negative(&self) -> bool {
        match self.ty {
            DataType::S8 => self.s8() < 0,
            DataType::S16 => self.s16() < 0,
            DataType::S32 | DataType::U32 => self.s32() < 0,
            DataType::F32 => self.f32().is_sign_negative(),
            DataType::F64 => self.f64().is_sign_negative(),
            _ => false,
        }
    }

    /// Whether an integer is 0 or a power of two.
    pub fn is_pow2(&self) -> bool {
        match self.ty {
            DataType::U64 | DataType::S64 => self.u64().count_ones() <= 1,
            _ => self.u32().count_ones() <= 1,
        }
    }

    /// Replaces an immediate by its logarithm, rounded down for an integer.
    pub fn apply_log2(&mut self) {
        match self.ty {
            DataType::F32 => self.set_f32(self.f32().log2()),
            DataType::F64 => self.set_f64(self.f64().log2()),
            DataType::U64 | DataType::S64 => self.set_u64((self.u64() | 1).ilog2().into()),
            _ => self.set_u32((self.u32() | 1).ilog2()),
        }
    }

    /// Compares an immediate of the type `f32`.
    pub fn compare(&self, cc: CondCode, value: f32) -> bool {
        let ours = self.f32();
        match cc.0 & 7 {
            1 => ours < value,
            2 => ours == value,
            3 => ours <= value,
            4 => ours > value,
            5 => ours != value,
            6 => ours >= value,
            7 => true,
            _ => false,
        }
    }
}

/// A place that writes a value: a result of an instruction.
#[doc(alias = "ValueDef")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DefRef {
    #[doc(alias = "getInsn")]
    pub insn: InsnId,
    pub index: u32,
}

/// A place that reads a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UseRef {
    /// An operand of an instruction.
    Src(InsnId, u32),
    /// A component of a derivative that a texture instruction takes.
    DPdx(InsnId, u32),
    DPdy(InsnId, u32),
    /// Offset and component of a texture instruction.
    Offset(InsnId, u32, u32),
}

impl UseRef {
    /// The instruction. The original does not know it for derivatives.
    #[doc(alias = "getInsn")]
    pub fn insn(self) -> Option<InsnId> {
        match self {
            Self::Src(insn, _) | Self::Offset(insn, ..) => Some(insn),
            Self::DPdx(..) | Self::DPdy(..) => None,
        }
    }
}

/// A register, a place in memory or an immediate.
#[doc(alias = "LValue")]
#[doc(alias = "Symbol")]
#[doc(alias = "ImmediateValue")]
#[derive(Clone, Debug)]
pub struct Value {
    pub reg: Storage,
    #[doc(alias = "livei")]
    pub live: Interval,
    /// The value that stands for all that get the same register, the value itself at first.
    #[doc(alias = "rep")]
    pub join: ValueId,
    /// The components of a wide register that a part of it covers.
    pub comp_mask: u8,
    pub compound: bool,
    pub ssa: bool,
    pub fixed_reg: bool,
    pub no_spill: bool,
    /// The symbol that an offset is relative to.
    #[doc(alias = "baseSym")]
    pub base: Option<ValueId>,
    /// The places that write this value or a value that was joined to it, in order.
    pub defs: Vec<DefRef>,
    pub(crate) uses: Vec<UseRef>,
}

impl Value {
    pub(crate) fn new(id: ValueId, reg: Storage) -> Self {
        Self {
            reg,
            live: Interval::default(),
            join: id,
            comp_mask: 0,
            compound: false,
            ssa: false,
            fixed_reg: false,
            no_spill: false,
            base: None,
            defs: Vec::new(),
            uses: Vec::new(),
        }
    }

    pub fn uses(&self) -> &[UseRef] {
        &self.uses
    }

    #[doc(alias = "refCount")]
    pub fn ref_count(&self) -> usize {
        self.uses.len()
    }

    /// The first instruction that writes the value.
    #[doc(alias = "getInsn")]
    pub fn insn(&self) -> Option<InsnId> {
        self.defs.first().map(|def| def.insn)
    }

    #[doc(alias = "inFile")]
    pub fn in_file(&self, file: DataFile) -> bool {
        self.reg.file == file
    }

    #[doc(alias = "asLValue")]
    pub fn is_lvalue(&self) -> bool {
        (DataFile::Gpr..=DataFile::LAST_REGISTER_FILE).contains(&self.reg.file)
    }

    #[doc(alias = "asSym")]
    pub fn is_symbol(&self) -> bool {
        self.reg.file >= DataFile::MemoryConst
    }

    #[doc(alias = "asImm")]
    pub fn is_imm(&self) -> bool {
        self.reg.file == DataFile::Immediate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediates() {
        let mut imm = Storage {
            ty: DataType::U32,
            ..Storage::default()
        };
        imm.set_u64(0x1_0000_0000);
        imm.set_u32(64);
        assert_eq!(imm.u64(), 0x1_0000_0040);
        assert!(imm.is_integer(64) && imm.is_pow2());
        imm.apply_log2();
        assert_eq!(imm.u32(), 6);
        imm.ty = DataType::F32;
        imm.set_f32(-0.0);
        assert!(imm.is_negative() && imm.is_integer(0));
        assert!(imm.compare(CondCode::GE, 0.0) && !imm.compare(CondCode::LT, 0.0));
        imm.set_sv(SysVal::Face, 3);
        assert_eq!(imm.sv(), (SysVal::Face, 3));
    }
}
