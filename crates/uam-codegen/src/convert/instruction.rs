// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{
    BlockId, CondCode, DataFile, DataType, EdgeKind, FlowTarget, InsnId, Op, RoundMode, ValueId,
    sub_op,
};
use uam_tgsi::{File, Opcode, membar};
use uam_types::Stage;

use super::{Channels, Converter, channels};
use crate::{Error, tables};

const UNBALANCED: Error = Error::Malformed("a branch or loop does not have both ends");

/// The first component of each pair that an instruction writes.
fn wide_channels(dst: &Channels) -> impl Iterator<Item = usize> + use<> {
    let first = (0..3).find(|&c| dst[c].is_some());
    let second = first.and_then(|first| (first + 2..3).find(|&c| dst[c].is_some()));
    first.into_iter().chain(second)
}

impl Converter<'_> {
    #[doc(alias = "handleInstruction")]
    pub(super) fn instruction(&mut self) -> Result<(), Error> {
        let insn = self.insn;
        self.d_type = tables::dst_type(insn.opcode);
        self.s_type = tables::src_type(insn.opcode);
        let result = insn.dst.first().filter(|_| insn.opcode != Opcode::Store);
        let mut registers = Channels::default();
        let mut dst = Channels::default();
        if let Some(result) = result {
            // An operand must not change before all components are read.
            let aliased = result.indirect.is_none()
                && insn
                    .src
                    .iter()
                    .any(|src| (src.file, src.index) == (result.file, result.index));
            for c in 0..4 {
                registers[c] = self.acquire(result, c)?;
                dst[c] = if aliased && registers[c].is_some() {
                    Some(self.scratch())
                } else {
                    registers[c]
                };
            }
        }
        self.operation(&mut dst)?;
        if let Some(result) = result {
            for c in 0..4 {
                let (Some(value), Some(register)) = (dst[c], registers[c]) else {
                    continue;
                };
                if value != register {
                    self.mov(register, value);
                }
                self.store(result, c, register)?;
            }
        }
        self.vertices = [None; 5];
        Ok(())
    }

    fn operation(&mut self, dst: &mut Channels) -> Result<(), Error> {
        use Opcode as T;
        const F32: DataType = DataType::F32;
        const U32: DataType = DataType::U32;
        const S32: DataType = DataType::S32;
        let opcode = self.insn.opcode;
        let op = tables::operation(opcode);
        let (d_type, s_type) = (self.d_type, self.s_type);
        match opcode {
            T::Add
            | T::Uadd
            | T::And
            | T::Div
            | T::Idiv
            | T::Udiv
            | T::Max
            | T::Min
            | T::Imax
            | T::Imin
            | T::Umax
            | T::Umin
            | T::Mod
            | T::Umod
            | T::Mul
            | T::Umul
            | T::ImulHi
            | T::UmulHi
            | T::Or
            | T::Shl
            | T::Ishr
            | T::Ushr
            | T::Xor => {
                for (c, dst) in channels(dst) {
                    let a = self.fetch(0, c)?;
                    let b = self.fetch(1, c)?;
                    let insn = self.op2(op, d_type, dst, a, b);
                    if matches!(opcode, T::ImulHi | T::UmulHi) {
                        self.prog[insn].sub_op = sub_op::MUL_HIGH;
                    }
                    self.prog[insn].precise = self.insn.precise;
                }
            }
            T::Mad | T::Umad | T::Fma => {
                for (c, dst) in channels(dst) {
                    let a = self.fetch(0, c)?;
                    let b = self.fetch(1, c)?;
                    let add = self.fetch(2, c)?;
                    let insn = self.op3(op, d_type, dst, a, b, add);
                    self.prog[insn].precise = self.insn.precise;
                }
            }
            T::Mov
            | T::Ceil
            | T::Flr
            | T::Trunc
            | T::Rcp
            | T::Sqrt
            | T::Iabs
            | T::Ineg
            | T::Not
            | T::Ddx
            | T::Ddy
            | T::DdxFine
            | T::DdyFine => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.op1(op, d_type, dst, src);
                }
            }
            T::Rsq => {
                let src = self.fetch(0, 0)?;
                let value = self.scratch();
                self.op1(Op::Abs, F32, value, src);
                self.op1(Op::Rsq, F32, value, value);
                self.replicate(dst, value, U32);
            }
            T::Arl => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let insn = self.cvt(S32, dst, F32, src);
                    self.prog[insn].rnd = RoundMode::M;
                }
            }
            T::Uarl => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.mov(dst, src);
                }
            }
            T::Pow => {
                let value = self.scratch();
                let a = self.fetch(0, 0)?;
                let b = self.fetch(1, 0)?;
                self.op2(op, F32, value, a, b);
                self.replicate(dst, value, F32);
            }
            T::Ex2 | T::Lg2 => {
                let value = self.scratch();
                let src = self.fetch(0, 0)?;
                self.op1(op, F32, value, src);
                self.replicate(dst, value, F32);
            }
            T::Cos | T::Sin => {
                let value = self.scratch();
                if dst[..3].iter().any(Option::is_some) {
                    let src = self.fetch(0, 0)?;
                    self.op1(Op::Presin, F32, value, src);
                    self.op1(op, F32, value, value);
                    self.replicate(&[dst[0], dst[1], dst[2], None], value, U32);
                }
                if dst[3].is_some() {
                    let src = self.fetch(0, 3)?;
                    self.op1(Op::Presin, F32, value, src);
                    self.op1(op, F32, dst[3], value);
                }
            }
            T::Dp2 => self.dot(dst, 2)?,
            T::Dp3 => self.dot(dst, 3)?,
            T::Dp4 => self.dot(dst, 4)?,
            T::Lrp => {
                for (c, dst) in channels(dst) {
                    let t = self.fetch(0, c)?;
                    let b = self.fetch(1, c)?;
                    let a = self.fetch(2, c)?;
                    let difference = self.ssa();
                    self.op2(Op::Sub, F32, difference, b, a);
                    self.op3(Op::Mad, F32, dst, difference, t, a);
                }
            }
            T::Ssg | T::Issg => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let (above, below) = (self.scratch(), self.scratch());
                    self.set(CondCode::GT, [s_type; 2], above, [src, self.zero]);
                    self.set(CondCode::LT, [s_type; 2], below, [src, self.zero]);
                    if s_type == F32 {
                        self.op2(Op::Sub, F32, dst, above, below);
                    } else {
                        self.op2(Op::Sub, S32, dst, below, above);
                    }
                }
            }
            T::Ucmp | T::Cmp => {
                let (cc, ty) = if opcode == T::Cmp {
                    (CondCode::LT, F32)
                } else {
                    (CondCode::NE, U32)
                };
                for (c, dst) in channels(dst) {
                    let cond = self.fetch(0, c)?;
                    let a = self.fetch(1, c)?;
                    let b = self.fetch(2, c)?;
                    if a == b {
                        self.mov(dst, a);
                    } else {
                        self.select(cc, ty, dst, [a, b, cond]);
                    }
                }
            }
            T::Frc => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let floor = self.scratch();
                    self.op1(Op::Floor, F32, floor, src);
                    self.op2(Op::Sub, F32, dst, src, floor);
                }
            }
            T::Round => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let insn = self.cvt(F32, dst, F32, src);
                    self.prog[insn].rnd = RoundMode::Ni;
                }
            }
            T::Slt
            | T::Sge
            | T::Seq
            | T::Sne
            | T::Fseq
            | T::Fsge
            | T::Fslt
            | T::Fsne
            | T::Isge
            | T::Islt
            | T::Useq
            | T::Usge
            | T::Uslt
            | T::Usne => {
                let cc = tables::set_cond(opcode).unwrap_or(CondCode::ALWAYS);
                for (c, dst) in channels(dst) {
                    let a = self.fetch(0, c)?;
                    let b = self.fetch(1, c)?;
                    self.set(cc, [d_type, s_type], dst, [a, b]);
                }
            }
            T::VoteAll | T::VoteAny | T::VoteEq => {
                let predicate = self.prog.new_lvalue(DataFile::Predicate);
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.set(CondCode::NE, [U32; 2], predicate, [src, self.zero]);
                    let vote = self.op1(op, d_type, predicate, predicate);
                    self.prog[vote].sub_op = match opcode {
                        T::VoteAll => sub_op::VOTE_ALL,
                        T::VoteAny => sub_op::VOTE_ANY,
                        _ => sub_op::VOTE_UNI,
                    };
                    self.cvt(U32, dst, DataType::U8, predicate);
                }
            }
            T::Ballot => {
                if dst[0].is_some() {
                    let src = self.src(0)?;
                    let condition = if src.file == File::Immediate {
                        let value = self.immediate(src, 0)?;
                        self.imm((value != 0).into())
                    } else {
                        let predicate = self.prog.new_lvalue(DataFile::Predicate);
                        let src = self.fetch(0, 0)?;
                        self.set(CondCode::NE, [U32; 2], predicate, [src, self.zero]);
                        predicate
                    };
                    let vote = self.op1(op, U32, dst[0], condition);
                    self.prog[vote].sub_op = sub_op::VOTE_ANY;
                }
                if dst[1].is_some() {
                    self.mov(dst[1], self.zero);
                }
            }
            T::ReadFirst | T::ReadInvoc => {
                let lane = if opcode == T::ReadFirst {
                    self.first_lane()
                } else {
                    self.fetch(1, 0)?
                };
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let mask = self.imm(0x1f);
                    let insn = self.op3(op, d_type, dst, src, lane, mask);
                    self.prog[insn].sub_op = sub_op::SHFL_IDX;
                }
            }
            T::KillIf => {
                let predicate = self.prog.new_lvalue(DataFile::Predicate);
                let mut done = 0u8;
                for c in 0..4 {
                    let swizzle = self.src(0)?.swizzle[c];
                    if done & 1 << swizzle != 0 {
                        continue;
                    }
                    done |= 1 << swizzle;
                    let src = self.fetch(0, c)?;
                    self.set(CondCode::LT, [F32; 2], predicate, [src, self.zero]);
                    let insn = self.op0(Op::Discard);
                    self.prog.set_predicate(insn, CondCode::P, predicate);
                }
            }
            T::Kill => {
                self.op0(Op::Discard);
            }
            T::Tex | T::TexLz | T::Txb | T::Txl | T::Txp | T::Lodq => {
                self.texture(dst, 1, (0, 3), None, None)?;
            }
            T::Txd => self.texture(dst, 3, (0, 3), None, Some([1, 2]))?,
            T::Tg4 => self.texture(dst, 2, (0, 3), None, None)?,
            T::Tex2 => self.texture(dst, 2, (0, 3), Some((1, 0)), None)?,
            T::Txb2 | T::Txl2 => self.texture(dst, 2, (1, 0), None, None)?,
            T::Txf | T::TxfLz => self.texel(dst)?,
            T::Txq | T::Txqs => self.texture_query(dst)?,
            T::F2i | T::F2u => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let insn = self.cvt(d_type, dst, s_type, src);
                    self.prog[insn].rnd = RoundMode::Z;
                }
            }
            T::I2f | T::U2f => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.cvt(d_type, dst, s_type, src);
                }
            }
            T::Pk2h => {
                let halves = [self.scratch(), self.scratch()];
                for (c, half) in halves.into_iter().enumerate() {
                    let src = self.fetch(0, c)?;
                    self.cvt(DataType::F16, half, F32, src);
                }
                for (_, dst) in channels(dst) {
                    let field = self.imm(0x1010);
                    self.op3(Op::Insbf, U32, dst, halves[1], field, halves[0]);
                }
            }
            T::Up2h => {
                let src = self.fetch(0, 0)?;
                for (c, dst) in channels(dst) {
                    let insn = self.cvt(F32, dst, DataType::F16, src);
                    self.prog[insn].sub_op = c as u16 & 1;
                }
            }
            T::Emit | T::Endprim => {
                if opcode == T::Emit
                    && let Some(viewport) = self.viewport
                {
                    let driver = self.driver();
                    let output = driver.outputs.get(driver.io.viewport_id as usize);
                    let address = output.map_or(0, |output| u32::from(output.slot[0]) * 4);
                    let bld = &mut self.bld;
                    let symbol = bld.mk_symbol(self.prog, DataFile::ShaderOutput, 0, U32, address);
                    bld.mk_store(self.prog, Op::Export, U32, symbol, None, viewport);
                }
                let stream = self.immediate(self.src(0)?, 0)?;
                if stream != 0 && op == Op::Restart || self.driver().geometry.max_vertices == 0 {
                    return Ok(());
                }
                let stream = self.imm(stream);
                let insn = self.op1(op, U32, None, stream);
                self.prog[insn].fixed = true;
            }
            T::If
            | T::Uif
            | T::Else
            | T::Endif
            | T::Bgnloop
            | T::Endloop
            | T::Brk
            | T::Cont
            | T::Ret
            | T::End => self.control_flow()?,
            T::Load => self.load(dst)?,
            T::Store => self.store_memory()?,
            T::Barrier => {
                let zero = self.imm(0);
                let insn = self.op2(Op::Bar, U32, None, zero, zero);
                self.prog[insn].fixed = true;
                self.prog[insn].sub_op = sub_op::BAR_SYNC;
            }
            T::Membar => {
                let level = self.immediate(self.src(0)?, 0)?;
                let insn = self.op0(Op::Membar);
                self.prog[insn].fixed = true;
                let scope = if level & !(membar::THREAD_GROUP | membar::SHARED) == 0 {
                    sub_op::MEMBAR_CTA
                } else {
                    sub_op::MEMBAR_GL
                };
                self.prog[insn].sub_op = sub_op::MEMBAR_M | scope;
            }
            T::Resq => self.size_query(dst)?,
            T::Ibfe | T::Ubfe => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let field = self.scratch();
                    let (offset, bits) = (self.src(1)?, self.src(2)?);
                    if offset.file == File::Immediate && bits.file == File::Immediate {
                        let value = self.immediate(bits, c)? << 8 | self.immediate(offset, c)?;
                        self.bld.load_imm(self.prog, field, value);
                    } else {
                        let offset = self.fetch(1, c)?;
                        let bits = self.fetch(2, c)?;
                        let place = self.imm(0x808);
                        self.op3(Op::Insbf, U32, field, bits, place, offset);
                    }
                    self.op2(Op::Extbf, d_type, dst, src, field);
                }
            }
            T::Bfi => {
                for (c, dst) in channels(dst) {
                    let base = self.fetch(0, c)?;
                    let insert = self.fetch(1, c)?;
                    let offset = self.fetch(2, c)?;
                    let bits = self.fetch(3, c)?;
                    let field = self.scratch();
                    let place = self.imm(0x808);
                    self.op3(Op::Insbf, U32, field, bits, place, offset);
                    self.op3(Op::Insbf, U32, dst, insert, field, base);
                }
            }
            T::Lsb => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    let reversed = self.scratch();
                    self.reverse_bits(reversed, src);
                    let insn = self.op1(Op::Bfind, U32, dst, reversed);
                    self.prog[insn].sub_op = sub_op::BFIND_SAMT;
                }
            }
            T::Imsb | T::Umsb => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.op1(Op::Bfind, s_type, dst, src);
                }
            }
            T::Brev => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.reverse_bits(dst, src);
                }
            }
            T::Popc => {
                for (c, dst) in channels(dst) {
                    let src = self.fetch(0, c)?;
                    self.op2(Op::Popcnt, U32, dst, src, src);
                }
            }
            T::InterpCentroid | T::InterpSample | T::InterpOffset => {
                self.interpolate_at(dst)?;
            }
            _ => match tables::atomic_op(opcode) {
                Some(sub_op) => self.atomic(dst, d_type, sub_op)?,
                None => self.wide_operation(dst, op)?,
            },
        }
        Ok(())
    }

    /// Operations with numbers of 64 bits, which are pairs of components.
    fn wide_operation(&mut self, dst: &mut Channels, op: Op) -> Result<(), Error> {
        use Opcode as T;
        const F32: DataType = DataType::F32;
        const S32: DataType = DataType::S32;
        let opcode = self.insn.opcode;
        let (d_type, s_type) = (self.d_type, self.s_type);
        match opcode {
            T::I642f | T::U642f | T::D2i | T::D2u | T::D2f => {
                for (i, (_, dst)) in channels(dst).enumerate().take(2) {
                    let src = self.ssa_wide();
                    self.merge(src, 0, i * 2)?;
                    self.convert(d_type, dst, s_type, src);
                }
            }
            T::I2i64 => {
                for c in wide_channels(dst) {
                    let low = self.fetch(0, c / 2)?;
                    dst[c] = Some(low);
                    let shift = self.load_imm(31);
                    self.op2(Op::Shr, S32, dst[c + 1], low, shift);
                }
            }
            T::U2i64 => {
                for c in wide_channels(dst) {
                    dst[c] = Some(self.fetch(0, c / 2)?);
                    dst[c + 1] = Some(self.zero);
                }
            }
            T::F2i64 | T::F2u64 | T::I2d | T::U2d | T::F2d => {
                for c in wide_channels(dst) {
                    let value = self.ssa_wide();
                    let src = self.fetch(0, c / 2)?;
                    self.convert(d_type, value, s_type, src);
                    self.split(dst, c, value);
                }
            }
            T::D2i64 | T::D2u64 | T::I642d | T::U642d => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    self.convert(d_type, value, s_type, src);
                    self.split(dst, c, value);
                }
            }
            T::I64neg => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    self.op2(Op::Sub, d_type, value, self.zero, src);
                    self.split(dst, c, value);
                }
            }
            T::I64abs => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    let halves = self.merge(src, 0, c)?;
                    self.op2(Op::Sub, d_type, value, self.zero, src);
                    let (negated, _) = self.bld.mk_split(self.prog, 4, value);
                    for i in 0..2 {
                        if let Some(dst) = dst[c + i] {
                            let srcs = [negated[i], halves[i], halves[1]];
                            self.select(CondCode::LT, S32, dst, srcs);
                        }
                    }
                }
            }
            T::Dabs | T::Dneg | T::Drcp | T::Dsqrt | T::Drsq | T::Dtrunc | T::Dceil | T::Dflr => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    self.op1(op, d_type, value, src);
                    self.split(dst, c, value);
                }
            }
            T::Dfrac => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    self.op1(Op::Floor, DataType::F64, value, src);
                    self.op2(Op::Sub, DataType::F64, value, src, value);
                    self.split(dst, c, value);
                }
            }
            T::U64seq
            | T::U64sne
            | T::U64slt
            | T::U64sge
            | T::I64slt
            | T::I64sge
            | T::Dslt
            | T::Dsge
            | T::Dseq
            | T::Dsne => {
                let cc = tables::set_cond(opcode).unwrap_or(CondCode::ALWAYS);
                for (i, (_, dst)) in channels(dst).enumerate().take(2) {
                    let srcs = [self.ssa_wide(), self.ssa_wide()];
                    self.merge(srcs[0], 0, i * 2)?;
                    self.merge(srcs[1], 1, i * 2)?;
                    self.set(cc, [d_type, s_type], dst, srcs);
                }
            }
            T::U64min | T::U64max | T::I64min | T::I64max => {
                let high_type = if d_type == DataType::S64 {
                    S32
                } else {
                    DataType::U32
                };
                self.d_type = high_type;
                for c in wide_channels(dst) {
                    let flag = self.bld.ssa(self.prog, 1, DataFile::Flags);
                    let a = self.fetch(0, c + 1)?;
                    let b = self.fetch(1, c + 1)?;
                    let high = self.op2(op, high_type, dst[c + 1], a, b);
                    self.prog[high].sub_op = sub_op::MINMAX_HIGH;
                    self.prog.set_flags_def(high, 1, flag);
                    let a = self.fetch(0, c)?;
                    let b = self.fetch(1, c)?;
                    let low = self.op2(op, DataType::U32, dst[c], a, b);
                    self.prog[low].sub_op = sub_op::MINMAX_LOW;
                    self.prog.set_flags_src(low, 2, flag);
                }
            }
            T::U64shl | T::I64shr | T::U64shr => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    let shift = self.fetch(1, c)?;
                    self.op2(op, d_type, value, src, shift);
                    self.split(dst, c, value);
                }
            }
            T::U64add | T::U64mul | T::Dadd | T::Dmul | T::Ddiv | T::Dmax | T::Dmin => {
                for c in wide_channels(dst) {
                    let (a, b, value) = (self.ssa_wide(), self.ssa_wide(), self.ssa_wide());
                    self.merge(a, 0, c)?;
                    self.merge(b, 1, c)?;
                    self.op2(op, d_type, value, a, b);
                    self.split(dst, c, value);
                }
            }
            T::Dmad | T::Dfma => {
                for c in wide_channels(dst) {
                    let [a, b, add, value] = std::array::from_fn(|_| self.ssa_wide());
                    self.merge(a, 0, c)?;
                    self.merge(b, 1, c)?;
                    self.merge(add, 2, c)?;
                    self.op3(op, d_type, value, a, b, add);
                    self.split(dst, c, value);
                }
            }
            T::Dround => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    self.merge(src, 0, c)?;
                    let insn = self.cvt(DataType::F64, value, DataType::F64, src);
                    self.prog[insn].rnd = RoundMode::Ni;
                    self.split(dst, c, value);
                }
            }
            T::Dssg => {
                for c in wide_channels(dst) {
                    let (src, value) = (self.ssa_wide(), self.ssa_wide());
                    let sign = self.ssa();
                    self.merge(src, 0, c)?;
                    let (above, below) = (self.scratch(), self.scratch());
                    let types = [F32, DataType::F64];
                    self.set(CondCode::GT, types, above, [src, self.zero]);
                    self.set(CondCode::LT, types, below, [src, self.zero]);
                    self.op2(Op::Sub, F32, sign, above, below);
                    self.cvt(DataType::F64, value, F32, sign);
                    self.split(dst, c, value);
                }
            }
            T::I64ssg => {
                for c in wide_channels(dst) {
                    let src = self.ssa_wide();
                    self.merge(src, 0, c)?;
                    let (above, below) = (self.scratch(), self.scratch());
                    let types = [DataType::U32, DataType::S64];
                    self.set(CondCode::GT, types, above, [src, self.zero]);
                    self.set(CondCode::LT, types, below, [src, self.zero]);
                    self.op2(Op::Sub, S32, dst[c], below, above);
                    let shift = self.load_imm(31);
                    self.op2(Op::Shr, S32, dst[c + 1], dst[c], shift);
                }
            }
            _ => return Err(Error::Unsupported(opcode)),
        }
        Ok(())
    }

    fn op0(&mut self, op: Op) -> InsnId {
        self.bld.mk_op(self.prog, op, DataType::None, None)
    }

    /// Copies a value to all components of the result.
    fn replicate(&mut self, dst: &Channels, value: ValueId, ty: DataType) {
        for (_, dst) in channels(dst) {
            self.op1(Op::Mov, ty, dst, value);
        }
    }

    /// Reads a pair of components into `dst` and returns them.
    fn merge(&mut self, dst: ValueId, s: usize, c: usize) -> Result<[ValueId; 2], Error> {
        let halves = [self.fetch(s, c)?, self.fetch(s, c + 1)?];
        self.op2(Op::Merge, DataType::U64, dst, halves[0], halves[1]);
        Ok(halves)
    }

    fn split(&mut self, dst: &mut Channels, c: usize, value: ValueId) {
        let (halves, _) = self.bld.mk_split(self.prog, 4, value);
        dst[c..c + 2].copy_from_slice(&halves.map(Some));
    }

    /// Converts a number and rounds towards zero if the result is an integer.
    fn convert(&mut self, d_type: DataType, dst: ValueId, s_type: DataType, src: ValueId) {
        let insn = self.cvt(d_type, dst, s_type, src);
        if !d_type.is_float() {
            self.prog[insn].rnd = RoundMode::Z;
        }
    }

    fn reverse_bits(&mut self, dst: ValueId, src: ValueId) {
        let all = self.imm(0x2000);
        let insn = self.op2(Op::Extbf, DataType::U32, dst, src, all);
        self.prog[insn].sub_op = sub_op::EXTBF_REV;
    }

    /// The number of the first active thread.
    fn first_lane(&mut self) -> ValueId {
        let value = self.scratch();
        let one = self.imm(1);
        let vote = self.op1(Op::Vote, DataType::U32, value, one);
        self.prog[vote].sub_op = sub_op::VOTE_ANY;
        self.reverse_bits(value, value);
        let find = self.op1(Op::Bfind, DataType::U32, value, value);
        self.prog[find].sub_op = sub_op::BFIND_SAMT;
        value
    }

    #[doc(alias = "buildDot")]
    fn dot(&mut self, dst: &Channels, dim: usize) -> Result<(), Error> {
        let a = self.fetch(0, 0)?;
        let b = self.fetch(1, 0)?;
        let sum = self.scratch();
        self.op2(Op::Mul, DataType::F32, sum, a, b);
        for c in 1..dim {
            let a = self.fetch(0, c)?;
            let b = self.fetch(1, c)?;
            self.op3(Op::Mad, DataType::F32, sum, a, b, sum);
        }
        self.replicate(dst, sum, DataType::U32);
        Ok(())
    }

    fn jump(&mut self, op: Op, target: Option<BlockId>) -> InsnId {
        let target = target.map_or(FlowTarget::None, FlowTarget::Block);
        let bld = &mut self.bld;
        bld.mk_flow(self.prog, op, target, CondCode::ALWAYS, None)
    }

    fn attach(&mut self, from: BlockId, to: BlockId, kind: EdgeKind) {
        self.prog.func.cfg.attach(from, to, kind);
    }

    /// Whether the block that the converter writes to already ends with a jump.
    fn is_terminated(&self) -> bool {
        self.prog.is_terminated(self.bld.bb())
    }

    /// Sets the target of the jump at the end of a block, if it is a branch.
    fn set_branch_target(&mut self, bb: BlockId, target: BlockId) -> bool {
        let Some(exit) = self.prog[bb].exit().filter(|&e| self.prog[e].op == Op::Bra) else {
            return false;
        };
        if let Some(flow) = self.prog[exit].flow_mut() {
            flow.target = FlowTarget::Block(target);
        }
        true
    }

    fn control_flow(&mut self) -> Result<(), Error> {
        let bb = self.bld.bb();
        match self.insn.opcode {
            Opcode::If | Opcode::Uif => {
                let then = self.prog.new_block();
                self.attach(bb, then, EdgeKind::Tree);
                self.branches.push(bb);
                self.forks.push(bb);
                let condition = self.fetch(0, 0)?;
                let bld = &mut self.bld;
                let (none, cc) = (FlowTarget::None, CondCode::NOT_P);
                let insn = bld.mk_flow(self.prog, Op::Bra, none, cc, condition);
                self.prog[insn].set_type(self.s_type, self.s_type);
                self.bld.set_block(then, true);
            }
            Opcode::Else => {
                let otherwise = self.prog.new_block();
                let fork = self.branches.pop().ok_or(UNBALANCED)?;
                self.attach(fork, otherwise, EdgeKind::Tree);
                self.branches.push(bb);
                self.set_branch_target(fork, otherwise);
                if !self.is_terminated() {
                    self.jump(Op::Bra, None);
                }
                self.bld.set_block(otherwise, true);
            }
            Opcode::Endif => {
                let join = self.prog.new_block();
                let previous = self.branches.pop().ok_or(UNBALANCED)?;
                let fork = self.forks.pop().ok_or(UNBALANCED)?;
                let previous_exit = self.prog[previous].exit();
                let falls_through = previous_exit.is_some_and(|exit| self.prog[exit].op == Op::Bra);
                if !self.is_terminated() {
                    // The hardware has a limited stack for joins.
                    if falls_through && self.forks.len() < 6 {
                        self.join(join, fork);
                    }
                    self.jump(Op::Bra, Some(join));
                    self.attach(bb, join, EdgeKind::Forward);
                }
                if falls_through {
                    self.attach(previous, join, EdgeKind::Forward);
                    self.set_branch_target(previous, join);
                }
                self.bld.set_block(join, true);
            }
            Opcode::Bgnloop => {
                let (begin, end) = (self.prog.new_block(), self.prog.new_block());
                self.loops.push(begin);
                self.breaks.push(end);
                let bound = &mut self.prog.func.loop_nesting_bound;
                *bound = (*bound).max(self.loops.len() as u32);
                self.jump(Op::Prebreak, Some(end));
                self.attach(bb, begin, EdgeKind::Tree);
                self.bld.set_block(begin, true);
                self.jump(Op::Precont, Some(begin));
            }
            Opcode::Endloop => {
                let begin = self.loops.pop().ok_or(UNBALANCED)?;
                if !self.is_terminated() {
                    self.jump(Op::Cont, Some(begin));
                    self.attach(bb, begin, EdgeKind::Back);
                }
                let end = self.breaks.pop().ok_or(UNBALANCED)?;
                self.bld.set_block(end, true);
                if self.prog.func.cfg.incident_count(end) == 0 {
                    self.attach(begin, end, EdgeKind::Tree);
                }
            }
            Opcode::Brk if !self.is_terminated() => {
                let end = *self.breaks.last().ok_or(UNBALANCED)?;
                self.jump(Op::Break, Some(end));
                self.attach(bb, end, EdgeKind::Cross);
            }
            Opcode::Cont if !self.is_terminated() => {
                let begin = *self.loops.last().ok_or(UNBALANCED)?;
                self.jump(Op::Cont, Some(begin));
                self.prog[begin].explicit_cont = true;
                self.attach(bb, begin, EdgeKind::Back);
            }
            Opcode::Ret if !self.is_terminated() => {
                let cfg = &self.prog.func.cfg;
                let (Some(root), Some(leave)) = (cfg.root(), self.prog.func.cfg_exit) else {
                    return Err(UNBALANCED);
                };
                let next = self.code.insns.get(self.ip + 1);
                if next.is_some_and(|next| next.opcode != Opcode::End) {
                    let entry = self.prog[root].entry();
                    if entry.is_none_or(|entry| self.prog[entry].op != Op::Preret) {
                        self.bld.set_block(root, false);
                        let insn = self.jump(Op::Preret, Some(leave));
                        self.prog[insn].fixed = true;
                        self.bld.set_block(bb, true);
                    }
                }
                let insn = self.jump(Op::Ret, None);
                self.prog[insn].fixed = true;
                self.attach(bb, leave, EdgeKind::Cross);
            }
            Opcode::End => {
                let leave = self.prog.func.cfg_exit.ok_or(UNBALANCED)?;
                self.attach(bb, leave, EdgeKind::Tree);
                self.bld.set_block(leave, true);
                if self.prog.stage == Stage::Fragment {
                    self.export_outputs();
                }
                let insn = self.op0(Op::Exit);
                self.prog[insn].terminator = true;
            }
            _ => {}
        }
        Ok(())
    }

    /// Lets the threads that go different ways from `fork` on wait for each other in `join`.
    #[doc(alias = "insertConvergenceOps")]
    fn join(&mut self, join: BlockId, fork: BlockId) {
        let insn = self.prog.new_flow(Op::Join, FlowTarget::None);
        self.prog[insn].fixed = true;
        self.prog.insert_head(join, insn);
        let join_at = self.prog.new_flow(Op::Joinat, FlowTarget::Block(join));
        self.prog[fork].join_at = Some(join_at);
        if let Some(exit) = self.prog[fork].exit() {
            self.prog.insert_before(exit, join_at);
        }
    }
}
