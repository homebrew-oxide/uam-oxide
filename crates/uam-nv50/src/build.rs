// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::collections::HashMap;

use crate::{
    BlockId, CondCode, DataFile, DataType, FlowTarget, InsnId, Op, Program, SysVal, TexTarget,
    ValueId, interp,
};

const IMMEDIATES: usize = 256;

/// Makes instructions and inserts them at a position.
///
/// It also keeps the immediates of 32 bits that it made, so it matters for the numbers of the
/// values which code shares a builder.
#[doc(alias = "BuildUtil")]
#[derive(Clone, Debug)]
pub struct Builder {
    bb: BlockId,
    pos: Option<InsnId>,
    tail: bool,
    /// A hash table by value.
    imms: [Option<ValueId>; IMMEDIATES],
    imm_count: usize,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            bb: BlockId(0),
            pos: None,
            tail: true,
            imms: [None; IMMEDIATES],
            imm_count: 0,
        }
    }
}

type Operand = Option<ValueId>;

impl Builder {
    /// Inserts at the end of a block or behind its phi functions.
    #[doc(alias = "setPosition")]
    pub fn set_block(&mut self, bb: BlockId, tail: bool) {
        self.bb = bb;
        self.pos = None;
        self.tail = tail;
    }

    /// Inserts in front of or behind an instruction.
    pub fn set_position(&mut self, prog: &Program, insn: InsnId, after: bool) {
        self.bb = prog.block_of(insn);
        self.pos = Some(insn);
        self.tail = after;
    }

    #[doc(alias = "getBB")]
    pub fn bb(&self) -> BlockId {
        self.bb
    }

    pub fn insert(&mut self, prog: &mut Program, insn: InsnId) {
        match self.pos {
            None if self.tail => prog.insert_tail(self.bb, insn),
            None => prog.insert_head(self.bb, insn),
            Some(pos) if self.tail => {
                prog.insert_after(pos, insn);
                self.pos = Some(insn);
            }
            Some(pos) => prog.insert_before(pos, insn),
        }
    }

    /// Makes a register that is not in SSA form.
    #[doc(alias = "getScratch")]
    pub fn scratch(&self, prog: &mut Program, size: u32, file: DataFile) -> ValueId {
        prog.new_lvalue_of_size(file, size as u8)
    }

    /// Makes a register in SSA form.
    #[doc(alias = "getSSA")]
    pub fn ssa(&self, prog: &mut Program, size: u32, file: DataFile) -> ValueId {
        let value = prog.new_lvalue_of_size(file, size as u8);
        prog[value].ssa = true;
        value
    }

    /// Makes a register of 4 bytes in SSA form.
    #[doc(alias = "getSSA")]
    pub fn ssa_gpr(&self, prog: &mut Program) -> ValueId {
        self.ssa(prog, 4, DataFile::Gpr)
    }

    pub fn mk_op(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: impl Into<Operand>,
    ) -> InsnId {
        let insn = prog.new_insn(op, ty);
        prog.set_def(insn, 0, dst);
        self.insert(prog, insn);
        if matches!(
            op,
            Op::Discard | Op::Exit | Op::Join | Op::Quadon | Op::Quadpop | Op::Emit | Op::Restart
        ) {
            prog[insn].fixed = true;
        }
        insn
    }

    fn mk_op_n<const N: usize>(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: Operand,
        srcs: [Operand; N],
    ) -> InsnId {
        let insn = prog.new_insn(op, ty);
        prog.set_def(insn, 0, dst);
        for (s, src) in srcs.into_iter().enumerate() {
            prog.set_src(insn, s, src);
        }
        self.insert(prog, insn);
        insn
    }

    pub fn mk_op1(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: impl Into<Operand>,
        src: impl Into<Operand>,
    ) -> InsnId {
        self.mk_op_n(prog, op, ty, dst.into(), [src.into()])
    }

    pub fn mk_op2(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: impl Into<Operand>,
        src0: impl Into<Operand>,
        src1: impl Into<Operand>,
    ) -> InsnId {
        self.mk_op_n(prog, op, ty, dst.into(), [src0.into(), src1.into()])
    }

    #[expect(clippy::too_many_arguments)]
    pub fn mk_op3(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: impl Into<Operand>,
        src0: impl Into<Operand>,
        src1: impl Into<Operand>,
        src2: impl Into<Operand>,
    ) -> InsnId {
        self.mk_op_n(
            prog,
            op,
            ty,
            dst.into(),
            [src0.into(), src1.into(), src2.into()],
        )
    }

    /// Like [`mk_op1`](Self::mk_op1), but returns `dst`.
    pub fn mk_op1v(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: ValueId,
        src: impl Into<Operand>,
    ) -> ValueId {
        self.mk_op1(prog, op, ty, dst, src);
        dst
    }

    /// Like [`mk_op2`](Self::mk_op2), but returns `dst`.
    pub fn mk_op2v(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: ValueId,
        src0: impl Into<Operand>,
        src1: impl Into<Operand>,
    ) -> ValueId {
        self.mk_op2(prog, op, ty, dst, src0, src1);
        dst
    }

    /// Like [`mk_op3`](Self::mk_op3), but returns `dst`.
    #[expect(clippy::too_many_arguments)]
    pub fn mk_op3v(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        dst: ValueId,
        src0: impl Into<Operand>,
        src1: impl Into<Operand>,
        src2: impl Into<Operand>,
    ) -> ValueId {
        self.mk_op3(prog, op, ty, dst, src0, src1, src2);
        dst
    }

    /// Loads from `mem`, at an address in a register if there is one.
    pub fn mk_load(
        &mut self,
        prog: &mut Program,
        ty: DataType,
        dst: impl Into<Operand>,
        mem: ValueId,
        address: impl Into<Operand>,
    ) -> InsnId {
        let insn = prog.new_insn(Op::Load, ty);
        prog.set_def(insn, 0, dst);
        prog.set_src(insn, 0, mem);
        prog.set_indirect(insn, 0, 0, address);
        self.insert(prog, insn);
        insn
    }

    /// Loads to a new register that is not in SSA form.
    pub fn mk_loadv(
        &mut self,
        prog: &mut Program,
        ty: DataType,
        mem: ValueId,
        address: impl Into<Operand>,
    ) -> ValueId {
        let dst = self.scratch(prog, ty.size(), DataFile::Gpr);
        self.mk_load(prog, ty, dst, mem, address);
        dst
    }

    pub fn mk_store(
        &mut self,
        prog: &mut Program,
        op: Op,
        ty: DataType,
        mem: ValueId,
        address: impl Into<Operand>,
        value: impl Into<Operand>,
    ) -> InsnId {
        let insn = prog.new_insn(op, ty);
        prog.set_src(insn, 0, mem);
        prog.set_src(insn, 1, value);
        prog.set_indirect(insn, 0, 0, address);
        self.insert(prog, insn);
        insn
    }

    /// Reads an input or output, with registers for the index of the attribute and the vertex.
    #[expect(clippy::too_many_arguments)]
    pub fn mk_fetch(
        &mut self,
        prog: &mut Program,
        dst: impl Into<Operand>,
        ty: DataType,
        file: DataFile,
        offset: i32,
        attribute: impl Into<Operand>,
        vertex: impl Into<Operand>,
    ) -> InsnId {
        let symbol = self.mk_symbol(prog, file, 0, ty, offset as u32);
        let insn = self.mk_op1(prog, Op::Vfetch, ty, dst, symbol);
        prog.set_indirect(insn, 0, 0, attribute);
        prog.set_indirect(insn, 0, 1, vertex);
        insn
    }

    /// Reads an input of a fragment shader. `mode` has bits from [`interp`].
    pub fn mk_interp(
        &mut self,
        prog: &mut Program,
        mode: u8,
        dst: impl Into<Operand>,
        offset: i32,
        address: impl Into<Operand>,
    ) -> InsnId {
        let (op, ty) = match mode & interp::MODE_MASK {
            interp::FLAT => (Op::Linterp, DataType::U32),
            interp::PERSPECTIVE => (Op::Pinterp, DataType::F32),
            _ => (Op::Linterp, DataType::F32),
        };
        let symbol = self.mk_symbol(prog, DataFile::ShaderInput, 0, ty, offset as u32);
        let insn = self.mk_op1(prog, op, ty, dst, symbol);
        prog.set_indirect(insn, 0, 0, address);
        prog[insn].ipa = mode;
        insn
    }

    /// Makes a move. The original uses the type `U32` if none is given.
    pub fn mk_mov(
        &mut self,
        prog: &mut Program,
        dst: impl Into<Operand>,
        src: impl Into<Operand>,
        ty: DataType,
    ) -> InsnId {
        self.mk_op1(prog, Op::Mov, ty, dst, src)
    }

    pub fn mk_mov_to_reg(&mut self, prog: &mut Program, id: i32, src: ValueId) -> InsnId {
        let ty = DataType::of_size(prog[src].reg.size.into());
        let dst = prog.new_lvalue(DataFile::Gpr);
        prog[dst].reg.set_id(id);
        self.mk_mov(prog, dst, src, ty)
    }

    pub fn mk_cvt(
        &mut self,
        prog: &mut Program,
        op: Op,
        dst_ty: DataType,
        dst: impl Into<Operand>,
        src_ty: DataType,
        src: impl Into<Operand>,
    ) -> InsnId {
        let insn = self.mk_op1(prog, op, dst_ty, dst, src);
        prog[insn].s_type = src_ty;
        insn
    }

    /// Compares `src0` and `src1`. The third operand is a predicate or, for `Slct`, the number that
    /// is compared with 0.
    #[expect(clippy::too_many_arguments)]
    pub fn mk_cmp(
        &mut self,
        prog: &mut Program,
        op: Op,
        cc: CondCode,
        dst_ty: DataType,
        dst: ValueId,
        src_ty: DataType,
        src0: impl Into<Operand>,
        src1: impl Into<Operand>,
        src2: impl Into<Operand>,
    ) -> InsnId {
        let insn = prog.new_cmp(op);
        let file = prog[dst].reg.file;
        let small = matches!(file, DataFile::Predicate | DataFile::Flags);
        prog[insn].set_type(if small { DataType::U8 } else { dst_ty }, src_ty);
        prog[insn].set_cmp(cc);
        prog.set_def(insn, 0, dst);
        prog.set_src(insn, 0, src0);
        prog.set_src(insn, 1, src1);
        if let Some(src2) = src2.into() {
            prog.set_src(insn, 2, src2);
        }
        if file == DataFile::Flags {
            prog[insn].flags_def = 0;
        }
        self.insert(prog, insn);
        insn
    }

    /// Reads a texture. Takes the results and operands up to the first `None`.
    #[expect(clippy::too_many_arguments)]
    pub fn mk_tex(
        &mut self,
        prog: &mut Program,
        op: Op,
        target: TexTarget,
        texture: u16,
        sampler: u16,
        defs: &[Operand],
        srcs: &[Operand],
    ) -> InsnId {
        let insn = prog.new_tex(op);
        for (d, def) in defs.iter().map_while(|def| *def).enumerate() {
            prog.set_def(insn, d, def);
        }
        for (s, src) in srcs.iter().map_while(|src| *src).enumerate() {
            prog.set_src(insn, s, src);
        }
        if let Some(tex) = prog[insn].tex_mut() {
            tex.tex.target = target;
            tex.tex.r = texture;
            tex.tex.s = sampler;
        }
        self.insert(prog, insn);
        insn
    }

    /// Makes a jump, with a condition if there is a predicate.
    pub fn mk_flow(
        &mut self,
        prog: &mut Program,
        op: Op,
        target: FlowTarget,
        cc: CondCode,
        predicate: impl Into<Operand>,
    ) -> InsnId {
        let insn = prog.new_flow(op, target);
        if let Some(predicate) = predicate.into() {
            prog.set_predicate(insn, cc, predicate);
        }
        self.insert(prog, insn);
        insn
    }

    /// Splits a value into two halves of `half_size` bytes. Returns the halves and the instruction,
    /// if one is needed.
    pub fn mk_split(
        &mut self,
        prog: &mut Program,
        half_size: u32,
        mut value: ValueId,
    ) -> ([ValueId; 2], Option<InsnId>) {
        let ty = DataType::of_size(half_size * 2);
        if prog[value].is_imm() {
            let dst = self.ssa(prog, half_size * 2, DataFile::Gpr);
            self.mk_mov(prog, dst, value, ty);
            value = dst;
        }
        let file = prog[value].reg.file;
        if file.is_memory() {
            let halves = [prog.clone_value(value), prog.clone_value(value)];
            for half in halves {
                prog[half].reg.size = half_size as u8;
            }
            let offset = prog[halves[1]].reg.offset().wrapping_add(half_size as i32);
            prog[halves[1]].reg.set_offset(offset);
            return (halves, None);
        }
        let halves = [
            self.ssa(prog, half_size, file),
            self.ssa(prog, half_size, file),
        ];
        let insn = self.mk_op1(prog, Op::Split, ty, halves[0], value);
        prog.set_def(insn, 1, halves[1]);
        (halves, Some(insn))
    }

    /// An immediate of 32 bits. The same one is returned for the same bits most of the time.
    pub fn mk_imm(&mut self, prog: &mut Program, bits: u32) -> ValueId {
        let mut at = hash(bits);
        while let Some(imm) = self.imms[at] {
            if prog[imm].reg.u32() == bits {
                return imm;
            }
            at = (at + 1) % IMMEDIATES;
        }
        let imm = prog.new_imm_u32(bits);
        if self.imm_count <= IMMEDIATES * 3 / 4 {
            self.imms[at] = Some(imm);
            self.imm_count += 1;
        }
        imm
    }

    #[doc(alias = "mkImm")]
    pub fn mk_imm_f32(&mut self, prog: &mut Program, value: f32) -> ValueId {
        self.mk_imm(prog, value.to_bits())
    }

    #[doc(alias = "mkImm")]
    pub fn mk_imm_f64(&mut self, prog: &mut Program, value: f64) -> ValueId {
        prog.new_imm_f64(value)
    }

    #[doc(alias = "mkImm")]
    pub fn mk_imm_u64(&mut self, prog: &mut Program, value: u64) -> ValueId {
        prog.new_imm(DataType::U64, value)
    }

    /// Moves an immediate to `dst` or, without one, to a new register that is not in SSA form.
    pub fn load_imm(&mut self, prog: &mut Program, dst: impl Into<Operand>, value: u32) -> ValueId {
        let dst = dst
            .into()
            .unwrap_or_else(|| self.scratch(prog, 4, DataFile::Gpr));
        let imm = self.mk_imm(prog, value);
        self.mk_op1v(prog, Op::Mov, DataType::U32, dst, imm)
    }

    #[doc(alias = "loadImm")]
    pub fn load_imm_f32(
        &mut self,
        prog: &mut Program,
        dst: impl Into<Operand>,
        value: f32,
    ) -> ValueId {
        let dst = dst
            .into()
            .unwrap_or_else(|| self.scratch(prog, 4, DataFile::Gpr));
        let imm = self.mk_imm_f32(prog, value);
        self.mk_op1v(prog, Op::Mov, DataType::F32, dst, imm)
    }

    #[doc(alias = "loadImm")]
    pub fn load_imm_f64(
        &mut self,
        prog: &mut Program,
        dst: impl Into<Operand>,
        value: f64,
    ) -> ValueId {
        let dst = dst
            .into()
            .unwrap_or_else(|| self.scratch(prog, 8, DataFile::Gpr));
        let imm = self.mk_imm_f64(prog, value);
        self.mk_op1v(prog, Op::Mov, DataType::F64, dst, imm)
    }

    pub fn mk_symbol(
        &self,
        prog: &mut Program,
        file: DataFile,
        file_index: i8,
        ty: DataType,
        address: u32,
    ) -> ValueId {
        let symbol = prog.new_symbol(file, file_index);
        let reg = &mut prog[symbol].reg;
        reg.set_offset(address as i32);
        reg.ty = ty;
        reg.size = ty.size() as u8;
        symbol
    }

    pub fn mk_sysval(&self, prog: &mut Program, sv: SysVal, index: u32) -> ValueId {
        let symbol = prog.new_symbol(DataFile::SystemValue, 0);
        let reg = &mut prog[symbol].reg;
        reg.ty = match sv {
            SysVal::Position
            | SysVal::Face
            | SysVal::YDir
            | SysVal::PointSize
            | SysVal::PointCoord
            | SysVal::ClipDistance
            | SysVal::TessOuter
            | SysVal::TessInner
            | SysVal::TessCoord => DataType::F32,
            _ => DataType::U32,
        };
        reg.set_sv(sv, index);
        symbol
    }
}

fn hash(bits: u32) -> usize {
    (bits % 273) as usize % IMMEDIATES
}

impl Program {
    /// Splits an instruction with 64 bits into two after the register allocation. Returns the one
    /// for the upper half, which follows the other one, or `None` if this is not possible.
    #[doc(alias = "split64BitOpPostRA")]
    pub fn split_64bit_op_post_ra(
        &mut self,
        lo: InsnId,
        zero: ValueId,
        carry: Option<ValueId>,
    ) -> Option<InsnId> {
        let op = self[lo].op;
        let half = match self[lo].d_type {
            DataType::U64 => DataType::U32,
            DataType::S64 => DataType::S32,
            DataType::F64 if op == Op::Mov => DataType::U32,
            _ => return None,
        };
        let src_count = match op {
            Op::Mov => 1,
            Op::Add | Op::Sub if carry.is_some() => 2,
            Op::Selp => 3,
            _ => return None,
        };
        self[lo].set_type(half, half);
        let def = self.clone_value(self[lo].def(0)?);
        self.set_def(lo, 0, def);
        self[def].reg.size = 4;

        let hi = self.clone_insn_forward(lo);
        self.insert_after(lo, hi);
        let def = self[hi].def(0)?;
        let next = self[def].reg.id() + 1;
        self[def].reg.set_id(next);

        for s in 0..src_count {
            let mut src = self[lo].src(s)?;
            if self[src].reg.size < 8 {
                self.set_src(hi, s, if s == 2 { src } else { zero });
                continue;
            }
            if self[src].ref_count() > 1 {
                src = self.clone_value(src);
                self.set_src(lo, s, src);
            }
            self[src].reg.size /= 2;
            let upper = self.clone_value(src);
            self.set_src(hi, s, upper);
            let reg = &mut self[upper].reg;
            match reg.file {
                DataFile::Immediate => reg.set_u64(reg.u64() >> 32),
                DataFile::MemoryConst
                | DataFile::MemoryShared
                | DataFile::ShaderInput
                | DataFile::ShaderOutput => reg.set_offset(reg.offset().wrapping_add(4)),
                _ => reg.set_id(reg.id() + 1),
            }
        }
        if src_count == 2 {
            self.set_flags_def(lo, 1, carry);
            let flags = self.src_count(hi, !0) as usize;
            self.set_flags_src(hi, flags, carry);
        }
        Some(hi)
    }
}

/// One component of a register or array of TGSI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub array: u32,
    pub array_index: u32,
    pub i: u32,
    pub c: u32,
}

/// Which value stands for which [`Location`].
#[derive(Clone, Debug, Default)]
pub struct ValueMap {
    values: HashMap<Location, ValueId>,
    locations: HashMap<ValueId, Location>,
}

impl ValueMap {
    pub fn value(&self, location: Location) -> Option<ValueId> {
        self.values.get(&location).copied()
    }

    pub fn location(&self, value: ValueId) -> Option<Location> {
        self.locations.get(&value).copied()
    }

    /// Adds a pair. What is there already stays.
    pub fn insert(&mut self, location: Location, value: ValueId) {
        self.values.entry(location).or_insert(value);
        self.locations.entry(value).or_insert(location);
    }
}

/// An array of vectors, either in registers or in memory.
#[doc(alias = "BuildUtil::DataArray")]
#[derive(Clone, Debug)]
pub struct DataArray {
    pub array: u32,
    pub array_index: u32,
    pub base: u32,
    /// The number of components in a vector and their size.
    pub vec_dim: u32,
    pub elt_size: u32,
    pub file: DataFile,
    /// Stands for the start of the array in memory.
    pub symbol: Option<ValueId>,
}

impl DataArray {
    #[doc(alias = "setup")]
    #[expect(clippy::too_many_arguments)]
    pub fn new(
        prog: &mut Program,
        array: u32,
        array_index: u32,
        base: u32,
        vec_dim: u32,
        elt_size: u32,
        file: DataFile,
        file_index: i8,
    ) -> Self {
        let symbol = file.is_memory().then(|| {
            let symbol = prog.new_symbol(file, file_index);
            let reg = &mut prog[symbol].reg;
            reg.set_offset(base as i32);
            reg.size = elt_size as u8;
            symbol
        });
        Self {
            array,
            array_index,
            base,
            vec_dim,
            elt_size,
            file,
            symbol,
        }
    }

    fn location(&self, i: u32, c: u32) -> Location {
        Location {
            array: self.array,
            array_index: self.array_index,
            i,
            c,
        }
    }

    pub fn exists(&self, map: &ValueMap, i: u32, c: u32) -> bool {
        self.symbol.is_some() || map.value(self.location(i, c)).is_some()
    }

    /// A register for a value that will be stored.
    pub fn acquire(
        &self,
        bld: &Builder,
        prog: &mut Program,
        map: &mut ValueMap,
        i: u32,
        c: u32,
    ) -> ValueId {
        if self.symbol.is_some() {
            bld.scratch(prog, self.elt_size, DataFile::Gpr)
        } else {
            self.register(prog, map, i, c)
        }
    }

    fn register(&self, prog: &mut Program, map: &mut ValueMap, i: u32, c: u32) -> ValueId {
        let location = self.location(i, c);
        map.value(location).unwrap_or_else(|| {
            let value = prog.new_lvalue(self.file);
            map.insert(location, value);
            value
        })
    }

    pub fn load(
        &self,
        bld: &mut Builder,
        prog: &mut Program,
        map: &mut ValueMap,
        [i, c]: [u32; 2],
        address: impl Into<Operand>,
    ) -> ValueId {
        if self.symbol.is_none() {
            return self.register(prog, map, i, c);
        }
        let symbol = self.symbol_at(prog, map, i, c);
        bld.mk_loadv(prog, DataType::of_size(self.elt_size), symbol, address)
    }

    pub fn store(
        &self,
        bld: &mut Builder,
        prog: &mut Program,
        map: &mut ValueMap,
        [i, c]: [u32; 2],
        address: impl Into<Operand>,
        value: ValueId,
    ) {
        if self.symbol.is_none() {
            let location = self.location(i, c);
            if map.value(location).is_none() {
                map.insert(location, value);
            }
            return;
        }
        let symbol = self.symbol_at(prog, map, i, c);
        let ty = DataType::of_size(prog[value].reg.size.into());
        bld.mk_store(prog, Op::Store, ty, symbol, address, value);
    }

    fn symbol_at(&self, prog: &mut Program, map: &mut ValueMap, i: u32, c: u32) -> ValueId {
        let location = self.location(i, c);
        map.value(location).unwrap_or_else(|| {
            let index = i.wrapping_mul(self.vec_dim).wrapping_add(c);
            let symbol = prog.new_symbol(self.file, 0);
            prog[symbol].base = self.symbol;
            let reg = &mut prog[symbol].reg;
            reg.size = self.elt_size as u8;
            reg.ty = DataType::of_size(self.elt_size);
            let offset = index.wrapping_mul(self.elt_size).wrapping_add(self.base);
            reg.set_offset(offset as i32);
            map.insert(location, symbol);
            symbol
        })
    }
}
