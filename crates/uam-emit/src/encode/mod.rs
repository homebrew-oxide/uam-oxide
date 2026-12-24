// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

//! The bits of each instruction.

mod control;
mod convert;
mod float;
mod integer;
mod memory;
mod texture;

use uam_nv50::{
    CondCode, DataFile, DataType, Insn, InsnId, Modifier, Op, Program, RoundMode, Value, ValueId,
};

/// Encodes an instruction, if there is an encoding for its operands. `behind` is the address of the
/// next word.
#[doc(alias = "CodeEmitterGM107::emitInstruction")]
pub fn encode(prog: &Program, id: InsnId, behind: u32) -> Option<u64> {
    let mut encoder = Encoder {
        prog,
        id,
        insn: &prog[id],
        behind,
        code: 0,
        is_valid: true,
    };
    encoder.instruction();
    encoder.is_valid.then_some(encoder.code)
}

/// The upper halves of the encodings of an operation: its last operand can be a register, in a
/// constant buffer or an immediate.
type Forms = [u32; 3];

struct Encoder<'a> {
    prog: &'a Program,
    id: InsnId,
    insn: &'a Insn,
    behind: u32,
    code: u64,
    /// Not set if an operand is in a file that the instruction cannot read. The original crashes
    /// or leaves the word as it is in memory.
    is_valid: bool,
}

impl<'a> Encoder<'a> {
    fn instruction(&mut self) {
        let insn = self.insn;
        let (to_float, from_float) = (insn.d_type.is_float(), insn.s_type.is_float());
        let is_double = insn.d_type == DataType::F64;
        let is_scalar = insn.tex().is_some_and(|tex| tex.tex.scalar);
        match insn.op {
            Op::Exit => self.jump_without_target(0xe300_0000),
            Op::Cont => self.jump_without_target(0xe350_0000),
            Op::Break => self.jump_without_target(0xe340_0000),
            Op::Ret => self.jump_without_target(0xe320_0000),
            Op::Join => self.jump_without_target(0xf0f8_0000),
            Op::Discard => self.jump_without_target(0xe330_0000),
            Op::Bra => self.bra(),
            Op::Precont => self.push_target(0xe2b0_0000),
            Op::Prebreak => self.push_target(0xe2a0_0000),
            Op::Preret => self.push_target(0xe270_0000),
            Op::Joinat => self.push_target(0xe290_0000),
            Op::Quadon => self.op_without_predicate(0xe370_0000),
            Op::Quadpop => self.op_without_predicate(0xe380_0000),
            Op::Mov => self.mov(),
            Op::Rdsv => self.rdsv(),
            Op::Cvt if self.prog.is_predicate_conversion(self.id) => self.mov(),
            Op::Abs | Op::Neg | Op::Sat | Op::Floor | Op::Ceil | Op::Trunc | Op::Cvt => {
                match (from_float, to_float) {
                    (true, true) => self.f2f(),
                    (true, false) => self.f2i(),
                    (false, true) => self.i2f(),
                    (false, false) => self.i2i(),
                }
            }
            Op::Shfl => self.shfl(),
            Op::Add | Op::Sub if is_double => self.dadd(),
            Op::Add | Op::Sub if to_float => self.fadd(),
            Op::Add | Op::Sub => self.iadd(),
            Op::Mul if is_double => self.dmul(),
            Op::Mul if to_float => self.fmul(),
            Op::Mul => self.imul(),
            Op::Mad | Op::Fma if is_double => self.dfma(),
            Op::Mad | Op::Fma if to_float => self.ffma(),
            Op::Mad | Op::Fma => self.imad(),
            Op::Shladd => self.iscadd(),
            Op::Xmad => self.xmad(),
            Op::Min | Op::Max if is_double => self.dmnmx(),
            Op::Min | Op::Max if to_float => self.fmnmx(),
            Op::Min | Op::Max => self.imnmx(),
            Op::Shl | Op::Shr if insn.s_type.size() == 8 => self.shf(),
            Op::Shl => self.shl(),
            Op::Shr => self.shr(),
            Op::Popcnt => self.popc(),
            Op::Insbf => self.bfi(),
            Op::Extbf => self.bfe(),
            Op::Bfind => self.flo(),
            Op::Slct if to_float => self.fcmp(),
            Op::Slct => self.icmp(),
            Op::Set | Op::SetAnd | Op::SetOr | Op::SetXor => {
                let to_predicate = self.prog.def_file(self.id, 0) == DataFile::Predicate;
                match (insn.s_type, to_predicate) {
                    (DataType::F64, false) => self.dset(),
                    (DataType::F64, true) => self.dsetp(),
                    (_, false) if from_float => self.fset(),
                    (_, true) if from_float => self.fsetp(),
                    (_, false) => self.iset(),
                    (_, true) => self.isetp(),
                }
            }
            Op::Selp => self.sel(),
            Op::Presin | Op::Preex2 => self.rro(),
            Op::Cos | Op::Sin | Op::Ex2 | Op::Lg2 | Op::Rcp | Op::Rsq | Op::Sqrt => self.mufu(),
            Op::And | Op::Or | Op::Xor => self.lop(),
            Op::Not => self.not(),
            Op::Load => match self.prog.src_file(self.id, 0) {
                DataFile::MemoryConst => self.ldc(),
                DataFile::MemoryLocal => self.ldl(),
                DataFile::MemoryShared => self.lds(),
                DataFile::MemoryGlobal => self.ldg(),
                _ => self.nop(),
            },
            Op::Store => match self.prog.src_file(self.id, 0) {
                DataFile::MemoryLocal => self.stl(),
                DataFile::MemoryShared => self.sts(),
                DataFile::MemoryGlobal => self.stg(),
                _ => self.nop(),
            },
            Op::Atom => self.atomic(),
            Op::Cctl => self.cctl(),
            Op::Vfetch => self.ald(),
            Op::Export => self.ast(),
            Op::Pfetch => self.isberd(),
            Op::Afetch => self.al2p(),
            Op::Linterp | Op::Pinterp => self.ipa(),
            Op::Pixld => self.pixld(),
            Op::Tex | Op::Txl | Op::Txf | Op::Txg if is_scalar => self.texs(),
            Op::Tex | Op::Txl | Op::Txb => self.tex(),
            Op::Txf => self.tld(),
            Op::Txg => self.tld4(),
            Op::Txd => self.txd(),
            Op::Txq => self.txq(),
            Op::Txlq => self.tmml(),
            Op::Texbar => self.depbar(),
            Op::Quadop => self.fswzadd(),
            Op::Emit | Op::Restart => self.out(),
            Op::Bar => self.bar(),
            Op::Membar => self.membar(),
            Op::Vote => self.vote(),
            Op::Sustb | Op::Sustp => self.sust(),
            Op::Suldb | Op::Suldp => self.suld(),
            Op::Suredb | Op::Suredp => self.sured(),
            _ => self.nop(),
        }
    }

    #[doc(alias = "emitField")]
    fn field(&mut self, at: u32, size: u32, value: u32) {
        let mask = (1u64 << size) - 1;
        self.code |= (u64::from(value) & mask) << at;
    }

    fn flag(&mut self, at: u32, value: bool) {
        self.field(at, 1, value.into());
    }

    /// Starts the encoding with its upper half and the predicate.
    #[doc(alias = "emitInsn")]
    fn op(&mut self, high: u32) {
        self.op_without_predicate(high);
        self.src_predicate(16, usize::try_from(self.insn.pred_src).ok());
        self.flag(
            19,
            self.insn.pred_src >= 0 && self.insn.cc == CondCode::NOT_P,
        );
    }

    fn op_without_predicate(&mut self, high: u32) {
        self.code = u64::from(high) << 32;
    }

    fn file(&self, s: usize) -> DataFile {
        self.prog.src_file(self.id, s)
    }

    fn src(&self, s: usize) -> Option<&'a Value> {
        self.insn.src(s).map(|value| &self.prog[value])
    }

    fn mods(&self, s: usize) -> Modifier {
        let src = self.insn.srcs().get(s);
        src.map_or(Modifier::NONE, |src| src.mods)
    }

    /// The value whose register all values that were joined to it have.
    fn joined(&self, value: Option<ValueId>) -> Option<&'a Value> {
        value.map(|value| &self.prog[self.prog[value].join])
    }

    /// The register in an index of an operand.
    fn indirect(&self, s: usize, dim: usize) -> Option<&'a Value> {
        self.insn.src(s)?;
        self.insn.indirect(s, dim).map(|value| &self.prog[value])
    }

    /// The flags and a missing value are encoded as the register that is always 0.
    #[doc(alias = "emitGPR")]
    fn gpr(&mut self, at: u32, value: Option<&Value>) {
        let value = value.filter(|value| !value.in_file(DataFile::Flags));
        self.field(at, 8, value.map_or(255, |value| value.reg.u32()));
    }

    fn src_gpr(&mut self, at: u32, s: usize) {
        self.gpr(at, self.joined(self.insn.src(s)));
    }

    fn def_gpr(&mut self, at: u32, d: usize) {
        self.gpr(at, self.joined(self.insn.def(d)));
    }

    /// The first operand and the first result, which most instructions have at the same place.
    fn src0_and_def(&mut self) {
        self.src_gpr(0x08, 0);
        self.def_gpr(0x00, 0);
    }

    /// Without a value this is the predicate that is always true.
    #[doc(alias = "emitPRED")]
    fn predicate(&mut self, at: u32, value: Option<&Value>) {
        self.field(at, 3, value.map_or(7, |value| value.reg.u32()));
    }

    fn src_predicate(&mut self, at: u32, s: impl Into<Option<usize>>) {
        let src = s.into().and_then(|s| self.insn.src(s));
        self.predicate(at, self.joined(src));
    }

    fn def_predicate(&mut self, at: u32, d: usize) {
        self.predicate(at, self.joined(self.insn.def(d)));
    }

    /// An address in memory, with its register at bit 8.
    #[doc(alias = "emitADDR")]
    fn address(&mut self, at: u32, size: u32, shift: u32, s: usize) {
        self.gpr(0x08, self.indirect(s, 0));
        let offset = self.src(s).map_or(0, |value| value.reg.offset());
        self.field(at, size, (offset >> shift) as u32);
    }

    /// A constant buffer and the offset in it.
    #[doc(alias = "emitCBUF")]
    fn constant(&mut self, buffer_at: u32, shift: u32, s: usize) {
        let Some(value) = self.src(s) else {
            return;
        };
        let buffer = (i32::from(value.reg.file_index) + 1) % 18;
        self.field(buffer_at, 5, buffer as u32);
        self.field(0x14, 16, (value.reg.offset() >> shift) as u32);
    }

    fn immediate(&self, s: usize) -> u32 {
        self.src(s).map_or(0, |value| value.reg.u32())
    }

    /// An immediate with 20 bits. A floating point number has only its upper bits there.
    #[doc(alias = "emitIMMD")]
    fn short_immediate(&mut self, s: usize) {
        let value = match self.insn.s_type {
            DataType::F32 | DataType::F16 => self.immediate(s) >> 12,
            DataType::F64 => self
                .src(s)
                .map_or(0, |value| (value.reg.u64() >> 44) as u32),
            _ => self.immediate(s),
        };
        self.field(56, 1, value >> 19);
        self.field(0x14, 19, value);
    }

    fn long_immediate(&mut self, s: usize) {
        self.field(0x14, 32, self.immediate(s));
    }

    /// Whether an operand is an immediate that needs all 32 bits.
    #[doc(alias = "longIMMD")]
    fn is_long_immediate(&self, s: usize) -> bool {
        let value = self.immediate(s);
        self.file(s) == DataFile::Immediate
            && if self.insn.s_type.is_float() {
                value & 0xfff != 0
            } else {
                !(-0x80000..=0x7ffff).contains(&(value as i32))
            }
    }

    /// Starts the encoding with an operand that can be anything.
    fn op_with(&mut self, [gpr, constant, imm]: Forms, s: usize) {
        match self.file(s) {
            DataFile::Gpr => {
                self.op(gpr);
                self.src_gpr(0x14, s);
            }
            DataFile::MemoryConst => {
                self.op(constant);
                self.constant(0x22, 2, s);
            }
            DataFile::Immediate => {
                self.op(imm);
                self.short_immediate(s);
            }
            _ => self.is_valid = false,
        }
    }

    /// Starts the encoding with the second and the third operand. The last form is for a third one
    /// in a constant buffer.
    fn op_with_two(&mut self, forms: Forms, constant: u32) {
        match self.file(2) {
            DataFile::Gpr => {
                self.op_with(forms, 1);
                self.src_gpr(0x27, 2);
            }
            DataFile::MemoryConst => {
                self.op(constant);
                self.src_gpr(0x27, 1);
                self.constant(0x22, 2, 2);
            }
            _ => self.is_valid = false,
        }
    }

    #[doc(alias = "emitCond3")]
    fn condition3(&mut self, at: u32, cc: CondCode) {
        self.field(at, 3, if cc.0 < 0x10 { cc.0.into() } else { 0 });
    }

    #[doc(alias = "emitCond4")]
    fn condition4(&mut self, at: u32, cc: CondCode) {
        let bits = match cc {
            CondCode::TR => 0xf,
            CondCode::U => 0,
            CondCode(bits) if bits < 0x10 => bits.into(),
            _ => 0,
        };
        self.field(at, 4, bits);
    }

    fn condition(&self) -> CondCode {
        self.insn.cmp().unwrap_or(CondCode::FL)
    }

    #[doc(alias = "emitSAT")]
    fn saturate(&mut self, at: u32) {
        self.flag(at, self.insn.saturate);
    }

    /// Whether the instruction writes the flags.
    #[doc(alias = "emitCC")]
    fn writes_flags(&mut self, at: u32) {
        self.flag(at, self.insn.flags_def >= 0);
    }

    /// Whether the instruction reads the carry.
    #[doc(alias = "emitX")]
    fn reads_flags(&mut self, at: u32) {
        self.flag(at, self.insn.flags_src >= 0);
    }

    #[doc(alias = "emitABS")]
    fn abs(&mut self, at: u32, s: usize) {
        self.flag(at, self.mods(s).has_abs());
    }

    #[doc(alias = "emitNEG")]
    fn neg(&mut self, at: u32, s: usize) {
        self.flag(at, self.mods(s).has_neg());
    }

    /// Whether the product of the first two operands is negated.
    #[doc(alias = "emitNEG2")]
    fn neg_product(&mut self, at: u32) {
        self.flag(at, self.mods(0).has_neg() != self.mods(1).has_neg());
    }

    #[doc(alias = "emitINV")]
    fn invert(&mut self, at: u32, s: usize) {
        self.flag(at, self.mods(s).has_not());
    }

    #[doc(alias = "emitFMZ")]
    fn denormals(&mut self, at: u32, size: u32) {
        let bits = u32::from(self.insn.dnz) << 1 | u32::from(self.insn.ftz);
        self.field(at, size, bits);
    }

    #[doc(alias = "emitRND")]
    fn round(&mut self, at: u32, mode: RoundMode) {
        let bits = match mode {
            RoundMode::N | RoundMode::Ni => 0,
            RoundMode::M | RoundMode::Mi => 1,
            RoundMode::P | RoundMode::Pi => 2,
            RoundMode::Z | RoundMode::Zi => 3,
        };
        self.field(at, 2, bits);
    }

    /// How a comparison is combined with the predicate in the third operand.
    fn combine(&mut self) {
        let bits = match self.insn.op {
            Op::SetOr => 1,
            Op::SetXor => 2,
            _ => 0,
        };
        self.field(0x2d, 2, bits);
        let combined = self.insn.op != Op::Set;
        self.src_predicate(0x27, combined.then_some(2));
    }

    /// The two predicates that a comparison writes.
    fn def_predicates(&mut self) {
        self.def_predicate(0x03, 0);
        self.def_predicate(0x00, 1);
    }
}

fn log2_size(ty: DataType) -> u32 {
    (ty.size() | 1).ilog2()
}
