// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! TGSI to machine IR.

mod instruction;
mod texture;

use uam_nv50::{
    BlockId, Builder, CondCode, DataArray, DataFile, DataType, InsnId, Op, ProgInfo, Program,
    SysVal, ValueId, ValueMap, Varying, interp,
};
use uam_tgsi::{Dst, File, Indirect, Instruction, MemoryType, Semantic, Src};
use uam_types::Stage;

use crate::scan::Source;
use crate::{Error, tables};

/// Converts a program. The facts that the driver needs are added to [`Program::driver`].
#[doc(alias = "makeFromTGSI")]
pub fn from_tgsi(tgsi: &uam_tgsi::Program, mut info: ProgInfo) -> Result<Program, Error> {
    let source = Source::scan(tgsi, &mut info)?;
    let mut prog = Program::new(info);
    prog.tls_size = prog.driver.bin.tls_space;
    let first = source.insns.first();
    let first = first.ok_or(Error::Malformed("there are no instructions"))?;
    Converter::new(&mut prog, &source, first).run()?;
    Ok(prog)
}

/// The registers for the four components of a result, `None` for those that are not written.
type Channels = [Option<ValueId>; 4];

/// The components that an instruction writes.
fn channels(dst: &Channels) -> impl Iterator<Item = (usize, ValueId)> + use<> {
    let dst = *dst;
    (0..4).filter_map(move |c| Some((c, dst[c]?)))
}

struct Converter<'a> {
    prog: &'a mut Program,
    bld: Builder,
    code: &'a Source<'a>,
    insn: &'a Instruction,
    ip: usize,
    d_type: DataType,
    s_type: DataType,
    values: ValueMap,
    temps: DataArray,
    /// The temporary registers that are indexed, in local memory.
    arrays: DataArray,
    addresses: DataArray,
    outputs: DataArray,
    zero: ValueId,
    /// The factor that undoes the division by w.
    frag_w: Option<ValueId>,
    /// The vertices that the operands of the current instruction are from.
    #[doc(alias = "vtxBase")]
    vertices: [Option<ValueId>; 5],
    #[doc(alias = "outBase")]
    out_base: Option<ValueId>,
    /// Keeps the output for the viewport until the vertex is emitted.
    viewport: Option<ValueId>,
    #[doc(alias = "condBBs")]
    branches: Vec<BlockId>,
    #[doc(alias = "joinBBs")]
    forks: Vec<BlockId>,
    /// The first block of each loop and the one behind it.
    loops: Vec<BlockId>,
    breaks: Vec<BlockId>,
}

/// `$self.op1(op, ty, dst, src)` and the like, short for the functions of [`Builder`].
macro_rules! builders {
    ($($name:ident = $builder:ident($($arg:ident),*);)*) => {$(
        fn $name(
            &mut self,
            op: Op,
            ty: DataType,
            dst: impl Into<Option<ValueId>>,
            $($arg: impl Into<Option<ValueId>>),*
        ) -> InsnId {
            self.bld.$builder(self.prog, op, ty, dst, $($arg),*)
        }
    )*};
}

impl<'a> Converter<'a> {
    fn new(prog: &'a mut Program, code: &'a Source<'a>, insn: &'a Instruction) -> Self {
        let mut array = |file: File, index, data_file| {
            DataArray::new(prog, file as u32, index, 0, 4, 4, data_file, 0)
        };
        let temps = array(File::Temporary, 0, DataFile::Gpr);
        let arrays = array(File::Temporary, 1, DataFile::MemoryLocal);
        let addresses = array(File::Address, 0, DataFile::Gpr);
        let outputs = array(File::Output, 0, DataFile::Gpr);
        let mut bld = Builder::default();
        let zero = bld.mk_imm(prog, 0);
        Self {
            prog,
            bld,
            code,
            insn,
            ip: 0,
            d_type: DataType::None,
            s_type: DataType::None,
            values: ValueMap::default(),
            temps,
            arrays,
            addresses,
            outputs,
            zero,
            frag_w: None,
            vertices: [None; 5],
            out_base: None,
            viewport: None,
            branches: Vec::new(),
            forks: Vec::new(),
            loops: Vec::new(),
            breaks: Vec::new(),
        }
    }

    fn run(&mut self) -> Result<(), Error> {
        let (entry, leave) = (self.prog.new_block(), self.prog.new_block());
        self.prog.set_entry(entry);
        self.prog.set_exit(leave);
        self.bld.set_block(entry, true);
        match self.prog.stage {
            Stage::TessCtrl => {
                let base = self.ssa();
                let lane = self.read_sysval(SysVal::LaneId, DataType::U32);
                let invocation = self.read_sysval(SysVal::InvocationId, DataType::U32);
                self.op2(Op::Sub, DataType::U32, base, lane, invocation);
                self.out_base = Some(base);
            }
            Stage::Fragment => {
                let position = self.bld.mk_sysval(self.prog, SysVal::Position, 3);
                let w = self.ssa();
                self.op1(Op::Rdsv, DataType::F32, w, position);
                self.op1(Op::Rcp, DataType::F32, w, w);
                self.frag_w = Some(w);
            }
            _ => {}
        }
        if self.driver().io.viewport_id >= 0 {
            self.viewport = Some(self.scratch());
        }
        let code = self.code;
        for (ip, &insn) in code.insns.iter().enumerate() {
            self.ip = ip;
            self.insn = insn;
            self.instruction()?;
        }
        Ok(())
    }

    fn driver(&self) -> &ProgInfo {
        &self.prog.driver
    }

    fn scratch(&mut self) -> ValueId {
        self.bld.scratch(self.prog, 4, DataFile::Gpr)
    }

    fn ssa(&mut self) -> ValueId {
        self.bld.ssa_gpr(self.prog)
    }

    fn ssa_wide(&mut self) -> ValueId {
        self.bld.ssa(self.prog, 8, DataFile::Gpr)
    }

    fn imm(&mut self, value: u32) -> ValueId {
        self.bld.mk_imm(self.prog, value)
    }

    fn load_imm(&mut self, value: u32) -> ValueId {
        self.bld.load_imm(self.prog, None, value)
    }

    fn load_imm_f32(&mut self, value: f32) -> ValueId {
        self.bld.load_imm_f32(self.prog, None, value)
    }

    builders! {
        op1 = mk_op1(a);
        op2 = mk_op2(a, b);
        op3 = mk_op3(a, b, c);
    }

    fn mov(&mut self, dst: impl Into<Option<ValueId>>, src: ValueId) -> InsnId {
        self.op1(Op::Mov, DataType::U32, dst, src)
    }

    fn cvt(
        &mut self,
        d_type: DataType,
        dst: impl Into<Option<ValueId>>,
        s_type: DataType,
        src: ValueId,
    ) -> InsnId {
        let bld = &mut self.bld;
        bld.mk_cvt(self.prog, Op::Cvt, d_type, dst, s_type, src)
    }

    fn set(
        &mut self,
        cc: CondCode,
        [d_type, s_type]: [DataType; 2],
        dst: ValueId,
        [a, b]: [ValueId; 2],
    ) -> InsnId {
        let bld = &mut self.bld;
        bld.mk_cmp(self.prog, Op::Set, cc, d_type, dst, s_type, a, b, None)
    }

    fn select(
        &mut self,
        cc: CondCode,
        ty: DataType,
        dst: ValueId,
        [a, b, cond]: [ValueId; 3],
    ) -> InsnId {
        let bld = &mut self.bld;
        bld.mk_cmp(self.prog, Op::Slct, cc, ty, dst, ty, a, b, cond)
    }

    fn read_sysval(&mut self, sv: SysVal, ty: DataType) -> ValueId {
        let dst = self.ssa();
        let symbol = self.bld.mk_sysval(self.prog, sv, 0);
        self.op1(Op::Rdsv, ty, dst, symbol);
        dst
    }

    fn src(&self, s: usize) -> Result<&'a Src, Error> {
        let missing = Error::Malformed("an operand is missing");
        self.insn.src.get(s).ok_or(missing)
    }

    fn dst(&self) -> Result<&'a Dst, Error> {
        let missing = Error::Malformed("a result is missing");
        self.insn.dst.first().ok_or(missing)
    }

    /// A component of an operand that is an immediate.
    #[doc(alias = "getValueU32")]
    fn immediate(&self, src: &Src, c: usize) -> Result<u32, Error> {
        self.code
            .immediates
            .get(src.index as usize)
            .and_then(|words| words.get(usize::from(src.swizzle[c])))
            .copied()
            .ok_or(Error::Malformed("an immediate is not declared"))
    }

    #[doc(alias = "srcToSym")]
    fn src_symbol(&mut self, src: &Src, c: usize) -> Result<ValueId, Error> {
        let c = usize::from(src.swizzle[c]);
        let file_index = src.dimension.map_or(0, |dimension| dimension.index);
        let address = i32::from(src.index) * 16 + c as i32 * 4;
        self.symbol(src.file, file_index, src.index.into(), c, address as u32)
    }

    #[doc(alias = "dstToSym")]
    fn dst_symbol(&mut self, dst: &Dst, c: usize) -> Result<ValueId, Error> {
        let address = i32::from(dst.index) * 16 + c as i32 * 4;
        self.symbol(dst.file, 0, dst.index.into(), c, address as u32)
    }

    /// Makes a symbol for a component of a register or, with a negative index, for an address.
    #[doc(alias = "makeSym")]
    fn symbol(
        &mut self,
        file: File,
        file_index: i16,
        index: i32,
        c: usize,
        address: u32,
    ) -> Result<ValueId, Error> {
        let (data_file, file_index) = match file {
            File::Memory => match self.code.memory_types.get(file_index as usize) {
                Some(MemoryType::Global) => (DataFile::MemoryGlobal, 0),
                Some(MemoryType::Shared) => (DataFile::MemoryShared, 0),
                _ => return Err(Error::Malformed("unknown type of memory")),
            },
            _ => (tables::data_file(file), file_index),
        };
        let symbol = self.prog.new_symbol(data_file, file_index as i8);
        let slot = |varyings: &[Varying]| {
            let varying = varyings.get(index as usize);
            let varying = varying.ok_or(Error::Malformed("a register is not declared"))?;
            Ok(i32::from(varying.slot[c]) * 4)
        };
        let offset = match data_file {
            DataFile::ShaderInput if index >= 0 => slot(&self.driver().inputs)?,
            DataFile::ShaderOutput if index >= 0 => slot(&self.driver().outputs)?,
            DataFile::SystemValue if index >= 0 => {
                let value = self.driver().sys_vals.get(index as usize);
                let sv = value.and_then(|value| tables::system_value(value.semantic));
                let sv = sv.ok_or(Error::Malformed("unknown system value"))?;
                self.prog[symbol].reg.set_sv(sv, c as u32);
                return Ok(symbol);
            }
            _ => address as i32,
        };
        self.prog[symbol].reg.set_offset(offset);
        Ok(symbol)
    }

    /// Reads an input of a fragment shader.
    fn interpolate(
        &mut self,
        src: &Src,
        c: usize,
        address: Option<ValueId>,
    ) -> Result<ValueId, Error> {
        let index = if address.is_some() { 0 } else { src.index };
        let input = self.driver().inputs.get(index as usize);
        let input = input.ok_or(Error::Malformed("an input is not declared"))?;
        let (op, mode) = interp_mode(input);
        let dst = self.scratch();
        let symbol = self.src_symbol(src, c)?;
        let insn = self.op1(op, DataType::F32, dst, symbol);
        if op == Op::Pinterp {
            self.prog.set_src(insn, 1, self.frag_w);
        }
        self.prog.set_indirect(insn, 0, 0, address);
        self.prog[insn].ipa = mode;
        Ok(dst)
    }

    #[doc(alias = "applySrcMod")]
    fn apply_modifiers(&mut self, src: &Src, mut value: ValueId) -> ValueId {
        let ty = tables::src_type(self.insn.opcode);
        for (set, op) in [(src.absolute, Op::Abs), (src.negate, Op::Neg)] {
            if set {
                let dst = self.scratch();
                self.op1(op, ty, dst, value);
                value = dst;
            }
        }
        value
    }

    /// The vertex that an input comes from.
    #[doc(alias = "getVertexBase")]
    fn vertex_base(
        &mut self,
        s: usize,
        index: i16,
        rel: Option<&Indirect>,
    ) -> Result<ValueId, Error> {
        if let Some(base) = self.vertices[s] {
            return Ok(base);
        }
        let rel = rel.map(|rel| self.fetch_indirect(rel)).transpose()?;
        let base = self.bld.ssa(self.prog, 4, DataFile::Address);
        let index = self.imm(index as i32 as u32);
        self.op2(Op::Pfetch, DataType::U32, base, index, rel);
        self.vertices[s] = Some(base);
        Ok(base)
    }

    /// The vertex of the patch that an output belongs to.
    #[doc(alias = "getOutputBase")]
    fn output_base(
        &mut self,
        s: usize,
        index: i16,
        rel: Option<&Indirect>,
    ) -> Result<ValueId, Error> {
        if let Some(base) = self.vertices[s] {
            return Ok(base);
        }
        let mut offset = self.load_imm(index as i32 as u32);
        if let Some(rel) = rel {
            let sum = self.ssa();
            let rel = self.fetch_indirect(rel)?;
            self.op2(Op::Add, DataType::U32, sum, rel, offset);
            offset = sum;
        }
        let base = self.ssa();
        self.op2(Op::Add, DataType::U32, base, self.out_base, offset);
        self.vertices[s] = Some(base);
        Ok(base)
    }

    /// Reads the register that is added to an index.
    fn fetch_indirect(&mut self, indirect: &Indirect) -> Result<ValueId, Error> {
        let src = Src {
            file: indirect.file,
            index: indirect.index,
            swizzle: [indirect.swizzle; 4],
            ..Src::default()
        };
        self.fetch_register(&src, 0, None)
    }

    /// Reads a component of an operand.
    #[doc(alias = "fetchSrc")]
    fn fetch(&mut self, s: usize, c: usize) -> Result<ValueId, Error> {
        let src = self.src(s)?;
        let value = self.fetch_operand(src, s, c)?;
        Ok(self.apply_modifiers(src, value))
    }

    /// Reads a component of an operand without its modifiers.
    fn fetch_operand(&mut self, src: &Src, s: usize, c: usize) -> Result<ValueId, Error> {
        let indirect = src.indirect.as_ref();
        let address = indirect.map(|i| self.fetch_indirect(i)).transpose()?;
        let mut base = None;
        if let Some(dimension) = &src.dimension {
            let rel = dimension.indirect.as_ref();
            base = match src.file {
                File::Output => Some(self.output_base(s, dimension.index, rel)?),
                File::Input => Some(self.vertex_base(s, dimension.index, rel)?),
                File::Constant => rel.map(|rel| self.fetch_indirect(rel)).transpose()?,
                _ => None,
            };
        }
        let value = self.fetch_register(src, c, address)?;
        if let Some(base) = base
            && let Some(insn) = self.prog[value].insn()
        {
            self.prog.set_indirect(insn, 0, 1, base);
        }
        Ok(value)
    }

    #[doc(alias = "shiftAddress")]
    fn shift_address(&mut self, index: Option<ValueId>) -> Option<ValueId> {
        let index = index?;
        let address = self.bld.ssa(self.prog, 4, DataFile::Address);
        let four = self.imm(4);
        self.op2(Op::Shl, DataType::U32, address, index, four);
        Some(address)
    }

    /// The array for a register and the index in it.
    #[doc(alias = "getArrayForFile")]
    #[doc(alias = "adjustTempIndex")]
    fn register(
        &self,
        file: File,
        index: i16,
        indirect: Option<&Indirect>,
    ) -> Result<(DataArray, u32), Error> {
        let index = i32::from(index);
        match file {
            File::Temporary => {
                let id = indirect
                    .map(|indirect| indirect.array_id)
                    .filter(|&id| id != 0);
                let id = id.or_else(|| self.code.temp_arrays.get(index as usize).copied());
                match self.code.array_offsets.get(&id.unwrap_or(0)) {
                    Some(offset) => Ok((self.arrays.clone(), (index + offset) as u32)),
                    None => Ok((self.temps.clone(), index as u32)),
                }
            }
            File::Address => Ok((self.addresses.clone(), index as u32)),
            File::Output => Ok((self.outputs.clone(), index as u32)),
            _ => Err(Error::Malformed("unknown register file")),
        }
    }

    /// Reads a component of a register, with `address` added to the index.
    #[doc(alias = "fetchSrc")]
    fn fetch_register(
        &mut self,
        src: &Src,
        c: usize,
        address: Option<ValueId>,
    ) -> Result<ValueId, Error> {
        let swizzle = usize::from(src.swizzle[c]);
        let (stage, index) = (self.prog.stage, src.index as usize);
        let missing = Error::Malformed("a register is not declared");
        match src.file {
            File::Immediate => {
                let value = self.immediate(src, c)?;
                Ok(self.load_imm(value))
            }
            File::Constant => {
                let symbol = self.src_symbol(src, c)?;
                let address = self.shift_address(address);
                let bld = &mut self.bld;
                Ok(bld.mk_loadv(self.prog, DataType::U32, symbol, address))
            }
            File::Input if stage == Stage::Fragment => {
                let input = self.driver().inputs.get(index);
                if address.is_none() && input.ok_or(missing)?.mask & 1 << swizzle == 0 {
                    return Ok(self.load_imm_f32(if swizzle == 3 { 1.0 } else { 0.0 }));
                }
                let address = self.shift_address(address);
                self.interpolate(src, c, address)
            }
            File::Input | File::Output => {
                let driver = self.driver();
                let varyings = if src.file == File::Input {
                    &driver.inputs
                } else {
                    &driver.outputs
                };
                let varying = varyings.get(index).ok_or(missing)?;
                let (semantic, patch) = (varying.semantic, varying.patch);
                if stage == Stage::Geometry && src.file == File::Input {
                    if address.is_none() && semantic == Semantic::PrimId {
                        return Ok(self.read_sysval(SysVal::PrimitiveId, DataType::U32));
                    }
                    if address.is_some() {
                        let symbol = self.src_symbol(src, c)?;
                        let bld = &mut self.bld;
                        return Ok(bld.mk_loadv(self.prog, DataType::U32, symbol, address));
                    }
                }
                let dst = self.ssa();
                let symbol = self.src_symbol(src, c)?;
                let address = self.shift_address(address);
                let bld = &mut self.bld;
                let insn = bld.mk_load(self.prog, DataType::U32, dst, symbol, address);
                self.prog[insn].per_patch = patch;
                Ok(dst)
            }
            File::SystemValue => {
                let driver = self.driver();
                let value = driver.sys_vals.get(index).ok_or(missing)?;
                let patch = value.patch;
                let constant = match value.semantic {
                    Semantic::ThreadId if driver.compute.num_threads.get(swizzle) == Some(&1) => {
                        Some(0)
                    }
                    Semantic::SubgroupEqMask
                    | Semantic::SubgroupLtMask
                    | Semantic::SubgroupLeMask
                    | Semantic::SubgroupGtMask
                    | Semantic::SubgroupGeMask
                        if swizzle > 0 =>
                    {
                        Some(0)
                    }
                    Semantic::SubgroupSize => Some(32),
                    _ => None,
                };
                if let Some(constant) = constant {
                    return Ok(self.load_imm(constant));
                }
                let dst = self.ssa();
                let symbol = self.src_symbol(src, c)?;
                let insn = self.op1(Op::Rdsv, DataType::U32, dst, symbol);
                self.prog[insn].per_patch = patch;
                Ok(dst)
            }
            file => {
                let (array, index) = self.register(file, src.index, src.indirect.as_ref())?;
                let address = self.shift_address(address);
                let at = [index, swizzle as u32];
                Ok(array.load(&mut self.bld, self.prog, &mut self.values, at, address))
            }
        }
    }

    /// The registers for the result of the current instruction.
    #[doc(alias = "acquireDst")]
    fn acquire(&mut self, dst: &Dst, c: usize) -> Result<Option<ValueId>, Error> {
        if dst.write_mask & 1 << c == 0
            || matches!(dst.file, File::Buffer | File::Memory | File::Image)
        {
            return Ok(None);
        }
        if dst.indirect.is_some() || dst.file == File::Output && self.prog.stage != Stage::Fragment
        {
            return Ok(Some(self.scratch()));
        }
        let (array, index) = self.register(dst.file, dst.index, None)?;
        let register = array.acquire(&self.bld, self.prog, &mut self.values, index, c as u32);
        Ok(Some(register))
    }

    #[doc(alias = "storeDst")]
    fn store(&mut self, dst: &Dst, c: usize, value: ValueId) -> Result<(), Error> {
        if self.insn.saturate {
            self.op1(Op::Sat, self.d_type, value, value);
        }
        let indirect = dst.indirect.as_ref();
        let address = indirect.map(|i| self.fetch_indirect(i)).transpose()?;
        let address = self.shift_address(address);
        if dst.file != File::Output || self.prog.stage == Stage::Fragment {
            let (array, index) = self.register(dst.file, dst.index, indirect)?;
            let at = [index, c as u32];
            array.store(
                &mut self.bld,
                self.prog,
                &mut self.values,
                at,
                address,
                value,
            );
            return Ok(());
        }
        let output = self.driver().outputs.get(dst.index as usize);
        let &output = output.ok_or(Error::Malformed("an output is not declared"))?;
        if address.is_none() && output.mask & 1 << c == 0 {
            return Ok(());
        }
        if output.semantic == Semantic::ViewportIndex
            && self.prog.stage == Stage::Geometry
            && let Some(viewport) = self.viewport
        {
            self.mov(viewport, value);
        } else {
            let symbol = self.dst_symbol(dst, c)?;
            let bld = &mut self.bld;
            let insn = bld.mk_store(self.prog, Op::Export, DataType::U32, symbol, address, value);
            self.prog[insn].per_patch = output.patch;
        }
        Ok(())
    }

    /// Writes the outputs of a fragment shader, which are in registers up to here.
    #[doc(alias = "exportOutputs")]
    fn export_outputs(&mut self) {
        for i in 0..self.driver().outputs.len() {
            let output = self.driver().outputs[i];
            for c in 0..4 {
                if !self.outputs.exists(&self.values, i as u32, c) {
                    continue;
                }
                let address = u32::from(output.slot[c as usize]) * 4;
                let bld = &mut self.bld;
                let symbol =
                    bld.mk_symbol(self.prog, DataFile::ShaderOutput, 0, DataType::F32, address);
                let at = [i as u32, c];
                let value = self
                    .outputs
                    .load(bld, self.prog, &mut self.values, at, None);
                if output.semantic == Semantic::Position {
                    self.op1(Op::Sat, DataType::F32, value, value);
                }
                let bld = &mut self.bld;
                bld.mk_store(self.prog, Op::Export, DataType::F32, symbol, None, value);
            }
        }
    }
}

#[doc(alias = "translateInterpMode")]
fn interp_mode(input: &Varying) -> (Op, u8) {
    let (op, mode) = if input.flat {
        (Op::Linterp, interp::FLAT)
    } else if input.linear {
        (Op::Linterp, interp::LINEAR)
    } else if input.sc {
        (Op::Pinterp, interp::SC)
    } else {
        (Op::Pinterp, interp::PERSPECTIVE)
    };
    (
        op,
        if input.centroid {
            mode | interp::CENTROID
        } else {
            mode
        },
    )
}
