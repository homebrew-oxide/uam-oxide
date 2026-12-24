// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::ops::{ControlFlow, Index, IndexMut};

use uam_types::Stage;

use crate::{
    Block, BlockId, CondCode, DataFile, DataType, DefRef, Extra, Flow, FlowTarget, Graph, Insn,
    InsnId, Modifier, Op, ProgInfo, Src, Storage, Tex, TexInsn, UseRef, Value, ValueId,
};

/// The shader. The original can have several functions, but the GLSL compiler inlines them all.
#[derive(Clone, Debug, Default)]
pub struct Function {
    pub cfg: Graph<BlockId>,
    pub cfg_exit: Option<BlockId>,
    /// An edge leads from each block to those that it dominates directly.
    pub dom_tree: Graph<BlockId>,
    /// The registers that the function changes.
    pub clobbers: Vec<ValueId>,
    /// The blocks in the order of the code, empty before the code is emitted.
    #[doc(alias = "bbArray")]
    pub order: Vec<BlockId>,
    pub loop_nesting_bound: u32,
    pub bin_pos: u32,
    pub bin_size: u32,
    pub tls_base: u32,
    pub tls_size: u32,
}

/// Everything that belongs to one shader.
///
/// Values and blocks stay until the end. The number of a deleted instruction is given to the next
/// new one.
#[derive(Clone, Debug)]
pub struct Program {
    pub stage: Stage,
    pub func: Function,
    /// What the driver tells the code generator and gets back.
    pub driver: ProgInfo,
    pub max_gpr: i32,
    pub tls_size: u32,
    pub bin_size: u32,
    pub fp64: bool,
    pub fp64_rcprsq: bool,
    pub int_divmod: bool,
    pub opt_level: u32,
    /// How many threads run at once, set by
    /// [`parse_driver_info`](Self::parse_driver_info).
    pub threads: u32,
    pub(crate) lvalues: Vec<Value>,
    pub(crate) rvalues: Vec<Value>,
    pub(crate) insns: Vec<Option<Insn>>,
    pub(crate) free_insns: Vec<InsnId>,
    pub(crate) blocks: Vec<Block>,
}

impl Index<ValueId> for Program {
    type Output = Value;

    fn index(&self, id: ValueId) -> &Value {
        let values = if id.is_lvalue() {
            &self.lvalues
        } else {
            &self.rvalues
        };
        &values[id.number() as usize]
    }
}

impl IndexMut<ValueId> for Program {
    fn index_mut(&mut self, id: ValueId) -> &mut Value {
        let values = if id.is_lvalue() {
            &mut self.lvalues
        } else {
            &mut self.rvalues
        };
        &mut values[id.number() as usize]
    }
}

impl Index<InsnId> for Program {
    type Output = Insn;

    fn index(&self, id: InsnId) -> &Insn {
        self.insns[id.0 as usize]
            .as_ref()
            .expect("the instruction was deleted")
    }
}

impl IndexMut<InsnId> for Program {
    fn index_mut(&mut self, id: InsnId) -> &mut Insn {
        self.insns[id.0 as usize]
            .as_mut()
            .expect("the instruction was deleted")
    }
}

impl Index<BlockId> for Program {
    type Output = Block;

    fn index(&self, id: BlockId) -> &Block {
        &self.blocks[id.0 as usize]
    }
}

impl IndexMut<BlockId> for Program {
    fn index_mut(&mut self, id: BlockId) -> &mut Block {
        &mut self.blocks[id.0 as usize]
    }
}

impl Program {
    pub fn new(driver: ProgInfo) -> Self {
        Self {
            stage: driver.stage,
            func: Function::default(),
            max_gpr: -1,
            tls_size: 0,
            bin_size: 0,
            fp64: false,
            fp64_rcprsq: false,
            int_divmod: false,
            opt_level: driver.opt_level.into(),
            threads: 0,
            lvalues: Vec::new(),
            rvalues: Vec::new(),
            insns: Vec::new(),
            free_insns: Vec::new(),
            blocks: Vec::new(),
            driver,
        }
    }

    /// The numbers of all registers.
    #[doc(alias = "allLValues")]
    pub fn lvalues(&self) -> impl DoubleEndedIterator<Item = ValueId> + ExactSizeIterator + use<> {
        (0..self.lvalues.len() as u32).map(ValueId::lvalue)
    }

    /// The numbers of all blocks, also of those that are not in the control flow graph.
    #[doc(alias = "allBBlocks")]
    pub fn blocks(&self) -> impl DoubleEndedIterator<Item = BlockId> + ExactSizeIterator + use<> {
        (0..self.blocks.len() as u32).map(BlockId)
    }

    /// The number that the next instruction may get at most. All instructions are below it.
    #[doc(alias = "allInsns.getSize")]
    pub fn insn_limit(&self) -> usize {
        self.insns.len()
    }

    pub fn new_block(&mut self) -> BlockId {
        self.blocks.push(Block::default());
        self.func.dom_tree.add_node();
        self.func.cfg.add_node()
    }

    /// Makes a register that is not in SSA form.
    #[doc(alias = "new_LValue")]
    pub fn new_lvalue(&mut self, file: DataFile) -> ValueId {
        let size = if file == DataFile::Predicate { 1 } else { 4 };
        self.new_lvalue_of_size(file, size)
    }

    /// Makes a register with the file and size of another one.
    #[doc(alias = "new_LValue")]
    pub fn new_lvalue_like(&mut self, value: ValueId) -> ValueId {
        let Storage { file, size, .. } = self[value].reg;
        self.new_lvalue_of_size(file, size)
    }

    pub(crate) fn new_lvalue_of_size(&mut self, file: DataFile, size: u8) -> ValueId {
        let mut reg = Storage {
            file,
            size,
            ..Storage::default()
        };
        reg.set_id(-1);
        self.add_lvalue(reg)
    }

    fn add_lvalue(&mut self, reg: Storage) -> ValueId {
        let id = ValueId::lvalue(self.lvalues.len() as u32);
        self.lvalues.push(Value::new(id, reg));
        id
    }

    fn add_rvalue(&mut self, reg: Storage) -> ValueId {
        let id = ValueId::rvalue(self.rvalues.len() as u32);
        self.rvalues.push(Value::new(id, reg));
        id
    }

    /// Makes a place in memory with offset 0, 4 bytes and no type.
    #[doc(alias = "new_Symbol")]
    pub fn new_symbol(&mut self, file: DataFile, file_index: i8) -> ValueId {
        self.add_rvalue(Storage {
            file,
            file_index,
            size: 4,
            ..Storage::default()
        })
    }

    /// Makes an immediate from a type and its bits.
    #[doc(alias = "new_ImmediateValue")]
    pub fn new_imm(&mut self, ty: DataType, bits: u64) -> ValueId {
        let size = ty.size() as u8;
        let mut reg = Storage {
            file: DataFile::Immediate,
            size,
            ty,
            ..Storage::default()
        };
        reg.set_u64(bits);
        self.add_rvalue(reg)
    }

    #[doc(alias = "new_ImmediateValue")]
    pub fn new_imm_u32(&mut self, value: u32) -> ValueId {
        self.new_imm(DataType::U32, value.into())
    }

    #[doc(alias = "new_ImmediateValue")]
    pub fn new_imm_f32(&mut self, value: f32) -> ValueId {
        self.new_imm(DataType::F32, value.to_bits().into())
    }

    #[doc(alias = "new_ImmediateValue")]
    pub fn new_imm_f64(&mut self, value: f64) -> ValueId {
        self.new_imm(DataType::F64, value.to_bits())
    }

    /// Makes another value in the same place. It is not in SSA form.
    #[doc(alias = "cloneShallow")]
    pub fn clone_value(&mut self, value: ValueId) -> ValueId {
        let Value { reg, base, .. } = self[value];
        let new = if value.is_lvalue() {
            self.add_lvalue(Storage {
                file_index: 0,
                ..reg
            })
        } else {
            self.add_rvalue(reg)
        };
        self[new].base = base;
        new
    }

    fn add_insn(&mut self, insn: Insn) -> InsnId {
        if let Some(id) = self.free_insns.pop() {
            self.insns[id.0 as usize] = Some(insn);
            return id;
        }
        self.insns.push(Some(insn));
        InsnId(self.insns.len() as u32 - 1)
    }

    /// Makes an instruction that is not in a block yet.
    #[doc(alias = "new_Instruction")]
    pub fn new_insn(&mut self, op: Op, ty: DataType) -> InsnId {
        self.add_insn(Insn::new(op, ty))
    }

    /// Makes a comparison of the type `f32`.
    #[doc(alias = "new_CmpInstruction")]
    pub fn new_cmp(&mut self, op: Op) -> InsnId {
        let extra = Extra::Cmp(CondCode::ALWAYS);
        self.add_insn(Insn {
            extra,
            ..Insn::new(op, DataType::F32)
        })
    }

    #[doc(alias = "new_TexInstruction")]
    pub fn new_tex(&mut self, op: Op) -> InsnId {
        let mut insn = Insn {
            extra: Extra::Tex(Box::default()),
            ..Insn::new(op, DataType::F32)
        };
        if op == Op::Txf {
            insn.s_type = DataType::U32;
        }
        self.add_insn(insn)
    }

    #[doc(alias = "new_FlowInstruction")]
    pub fn new_flow(&mut self, op: Op, target: FlowTarget) -> InsnId {
        let flow = Flow {
            target,
            all_warp: false,
            absolute: false,
            limit: false,
            indirect: false,
        };
        let mut insn = Insn {
            extra: Extra::Flow(flow),
            ..Insn::new(op, DataType::None)
        };
        insn.terminator = match op {
            Op::Bra | Op::Cont | Op::Break | Op::Ret | Op::Exit => true,
            Op::Join => target != FlowTarget::None,
            _ => false,
        };
        self.add_insn(insn)
    }

    /// Makes a copy that writes the same values. It is not in a block.
    #[doc(alias = "cloneShallow")]
    pub fn clone_insn(&mut self, insn: InsnId) -> InsnId {
        self.clone_with(insn, |_, value| value)
    }

    /// Makes a copy that writes new values, except those that it also reads.
    #[doc(alias = "cloneForward")]
    pub fn clone_insn_forward(&mut self, insn: InsnId) -> InsnId {
        let mut map: Vec<_> = self[insn]
            .src_values()
            .map(|value| (value, value))
            .collect();
        self.clone_with(insn, |prog, value| {
            if let Some(&(_, new)) = map.iter().find(|&&(old, _)| old == value) {
                return new;
            }
            let new = prog.clone_value(value);
            map.push((value, new));
            new
        })
    }

    /// Copies what the original copies, so the size of the code, `fixed`, `precise` and the
    /// indirect registers of the operands are lost.
    fn clone_with(
        &mut self,
        insn: InsnId,
        mut map: impl FnMut(&mut Self, ValueId) -> ValueId,
    ) -> InsnId {
        let old = self[insn].clone();
        let new = match &old.extra {
            Extra::None => self.new_insn(old.op, old.d_type),
            Extra::Cmp(cc) => {
                let new = self.new_cmp(old.op);
                self[new].d_type = old.d_type;
                self[new].extra = Extra::Cmp(*cc);
                new
            }
            Extra::Tex(_) => self.new_tex(old.op),
            Extra::Flow(flow) => {
                let new = self.new_flow(old.op, FlowTarget::None);
                self[new].extra = Extra::Flow(Flow {
                    indirect: false,
                    ..*flow
                });
                new
            }
        };
        for (d, value) in old.def_values().enumerate() {
            let value = map(self, value);
            self.set_def(new, d, value);
        }
        for (s, value) in old.src_values().enumerate() {
            let value = map(self, value);
            self.set_src(new, s, value);
            self[new].srcs[s].mods = old.srcs[s].mods;
        }
        if let Extra::Tex(tex) = &old.extra {
            self.clone_tex(old.op, tex, new);
        }
        let insn = &mut self[new];
        insn.s_type = old.s_type;
        insn.cc = old.cc;
        insn.rnd = old.rnd;
        insn.cache = old.cache;
        insn.sub_op = old.sub_op;
        insn.saturate = old.saturate;
        insn.join = old.join;
        insn.exit = old.exit;
        insn.mask = old.mask;
        insn.ftz = old.ftz;
        insn.dnz = old.dnz;
        insn.ipa = old.ipa;
        insn.lanes = old.lanes;
        insn.per_patch = old.per_patch;
        insn.post_factor = old.post_factor;
        insn.pred_src = old.pred_src;
        insn.flags_def = old.flags_def;
        insn.flags_src = old.flags_src;
        new
    }

    fn clone_tex(&mut self, op: Op, old: &TexInsn, new: InsnId) {
        let Extra::Tex(tex) = &mut self[new].extra else {
            return;
        };
        tex.tex = old.tex.clone();
        let mut refs = Vec::new();
        if op == Op::Txd {
            for c in 0..old.tex.target.dim() {
                refs.push((UseRef::DPdx(new, c as u32), old.dpdx[c]));
                refs.push((UseRef::DPdy(new, c as u32), old.dpdy[c]));
            }
        }
        for (n, offset) in old
            .offset
            .iter()
            .take(old.tex.use_offsets.max(0) as usize)
            .enumerate()
        {
            for (c, src) in offset.iter().enumerate() {
                refs.push((UseRef::Offset(new, n as u32, c as u32), *src));
            }
        }
        for (place, src) in refs {
            self.set_ref(place, src.value);
            let new = self.ref_mut(place);
            new.mods = src.mods;
            new.indirect = src.indirect;
        }
    }

    /// Deletes an instruction. Its number is free again if it was in a block.
    #[doc(alias = "delete_Instruction")]
    pub fn delete_insn(&mut self, insn: InsnId) {
        if self[insn].bb.is_some() {
            self.remove(insn);
            self.free_insns.push(insn);
        }
        for s in 0..self[insn].srcs.len() {
            self.set_src(insn, s, None);
        }
        for d in 0..self[insn].defs.len() {
            self.set_def(insn, d, None);
        }
        if matches!(self[insn].extra, Extra::Tex(_)) {
            for c in 0..3 {
                self.set_dpdx(insn, c, None);
                self.set_dpdy(insn, c, None);
                for n in 0..4 {
                    self.set_offset(insn, n, c, None);
                }
            }
        }
        self.insns[insn.0 as usize] = None;
    }

    pub(crate) fn ref_mut(&mut self, place: UseRef) -> &mut Src {
        let (UseRef::Src(insn, _)
        | UseRef::DPdx(insn, _)
        | UseRef::DPdy(insn, _)
        | UseRef::Offset(insn, ..)) = place;
        let insn = &mut self[insn];
        match (place, &mut insn.extra) {
            (UseRef::DPdx(_, c), Extra::Tex(tex)) => &mut tex.dpdx[c as usize],
            (UseRef::DPdy(_, c), Extra::Tex(tex)) => &mut tex.dpdy[c as usize],
            (UseRef::Offset(_, n, c), Extra::Tex(tex)) => &mut tex.offset[n as usize][c as usize],
            (UseRef::Src(_, s), _) => &mut insn.srcs[s as usize],
            _ => unreachable!("{place:?} is not a texture instruction"),
        }
    }

    fn set_ref(&mut self, place: UseRef, value: Option<ValueId>) {
        let old = std::mem::replace(&mut self.ref_mut(place).value, value);
        if old == value {
            return;
        }
        if let Some(old) = old {
            let uses = &mut self[old].uses;
            if let Some(at) = uses.iter().rposition(|&other| other == place) {
                uses.swap_remove(at);
            }
        }
        if let Some(value) = value {
            self[value].uses.push(place);
        }
    }

    /// Sets a result, also behind the last one.
    pub fn set_def(&mut self, insn: InsnId, d: usize, value: impl Into<Option<ValueId>>) {
        let value = value.into();
        let defs = &mut self[insn].defs;
        if d >= defs.len() {
            defs.resize(d + 1, None);
        }
        let old = std::mem::replace(&mut defs[d], value);
        if old == value {
            return;
        }
        let place = DefRef {
            insn,
            index: d as u32,
        };
        if let Some(old) = old {
            self[old].defs.retain(|&def| def != place);
        }
        if let Some(value) = value {
            self[value].defs.push(place);
        }
    }

    /// Sets the value of an operand, also behind the last one. The modifier stays.
    pub fn set_src(&mut self, insn: InsnId, s: usize, value: impl Into<Option<ValueId>>) {
        let srcs = &mut self[insn].srcs;
        if s >= srcs.len() {
            srcs.resize(s + 1, Src::default());
        }
        self.set_ref(UseRef::Src(insn, s as u32), value.into());
    }

    /// Sets value and modifier of an operand to those of another one.
    #[doc(alias = "setSrc")]
    pub fn set_src_ref(&mut self, insn: InsnId, s: usize, src: Src) {
        self.set_src(insn, s, src.value);
        self[insn].srcs[s].mods = src.mods;
    }

    #[doc(alias = "dPdx")]
    pub fn set_dpdx(&mut self, insn: InsnId, c: usize, value: impl Into<Option<ValueId>>) {
        self.set_ref(UseRef::DPdx(insn, c as u32), value.into());
    }

    #[doc(alias = "dPdy")]
    pub fn set_dpdy(&mut self, insn: InsnId, c: usize, value: impl Into<Option<ValueId>>) {
        self.set_ref(UseRef::DPdy(insn, c as u32), value.into());
    }

    /// Sets a component of an offset that is not constant.
    pub fn set_offset(
        &mut self,
        insn: InsnId,
        n: usize,
        c: usize,
        value: impl Into<Option<ValueId>>,
    ) {
        self.set_ref(UseRef::Offset(insn, n as u32, c as u32), value.into());
    }

    /// Lets everything that reads a result read another value. With `set_def` the instruction also
    /// writes that value.
    #[doc(alias = "ValueDef::replace")]
    pub fn replace_def(
        &mut self,
        insn: InsnId,
        d: usize,
        with: ValueId,
        mods: Modifier,
        set_def: bool,
    ) {
        let Some(value) = self[insn].def(d) else {
            return;
        };
        if value == with {
            return;
        }
        let uses = std::mem::take(&mut self[value].uses);
        for &place in &uses {
            let src = self.ref_mut(place);
            src.value = Some(with);
            src.mods *= mods;
        }
        self[with].uses.extend(uses);
        if set_def {
            self.set_def(insn, d, with);
        }
    }

    /// Whether all instructions that read a result can have a modifier instead.
    #[doc(alias = "ValueDef::mayReplace")]
    pub fn may_replace_def(&self, insn: InsnId, d: usize, mods: Modifier) -> bool {
        if mods.is_none() {
            return true;
        }
        let (Some(_), Some(value)) = (self[insn].bb, self[insn].def(d)) else {
            return false;
        };
        self[value].uses.iter().all(|&place| {
            let UseRef::Src(user, s) = place else {
                return false;
            };
            let others = self[user].src_values().enumerate();
            others
                .filter(|&(_, src)| src == value)
                .all(|(other, _)| other == s as usize)
                && self.is_mod_supported(user, s as usize, mods)
        })
    }

    pub fn swap_sources(&mut self, insn: InsnId, a: usize, b: usize) {
        let (src_a, src_b) = (self[insn].srcs[a], self[insn].srcs[b]);
        self.set_src_ref(insn, a, src_b);
        self.set_src_ref(insn, b, src_a);
    }

    /// Moves the operands from `s` on by `delta` places. A negative number removes those in front.
    pub fn move_sources(&mut self, insn: InsnId, s: usize, delta: isize) {
        if delta == 0 {
            return;
        }
        let count = self[insn].src_values().count();
        let adjust = |index: &mut i8| {
            let at = isize::from(*index);
            if at >= s as isize {
                *index = (at + delta) as i8;
            } else if delta < 0 && at >= s as isize + delta {
                *index = -1;
            }
        };
        let changed = &mut self[insn];
        for src in &mut changed.srcs[..count] {
            src.indirect.iter_mut().for_each(adjust);
        }
        adjust(&mut changed.pred_src);
        adjust(&mut changed.flags_src);
        if let Some(tex) = changed.tex_mut() {
            adjust(&mut tex.tex.r_indirect_src);
            adjust(&mut tex.tex.s_indirect_src);
        }
        let to = |from: usize| from.saturating_add_signed(delta);
        if delta > 0 {
            for from in (s..count).rev() {
                let src = self[insn].srcs[from];
                self.set_src_ref(insn, to(from), src);
            }
        } else {
            for from in s..count {
                let src = self[insn].srcs[from];
                self.set_src_ref(insn, to(from), src);
            }
            for unused in to(count.max(s))..count {
                self.set_src(insn, unused, None);
            }
        }
    }

    /// The first place behind the operands.
    fn free_src(&self, insn: InsnId) -> usize {
        let srcs = &self[insn].srcs;
        srcs.iter()
            .rposition(|src| src.value.is_some())
            .map_or(0, |last| last + 1)
    }

    /// Sets the register that is added to an index of an operand.
    pub fn set_indirect(
        &mut self,
        insn: InsnId,
        s: usize,
        dim: usize,
        value: impl Into<Option<ValueId>>,
    ) {
        let value = value.into();
        let p = match usize::try_from(self[insn].srcs[s].indirect[dim]) {
            Ok(p) => p,
            Err(_) if value.is_none() => return,
            Err(_) => self.free_src(insn),
        };
        self.set_src(insn, p, value);
        let srcs = &mut self[insn].srcs;
        srcs[p].used_as_ptr = value.is_some();
        srcs[s].indirect[dim] = if value.is_some() { p as i8 } else { -1 };
    }

    /// Sets the register that is added to the number of the texture.
    #[doc(alias = "setIndirectR")]
    pub fn set_indirect_r(&mut self, insn: InsnId, value: impl Into<Option<ValueId>>) {
        self.set_indirect_tex(insn, value.into(), |tex| &mut tex.r_indirect_src);
    }

    /// Sets the register that is added to the number of the sampler.
    #[doc(alias = "setIndirectS")]
    pub fn set_indirect_s(&mut self, insn: InsnId, value: impl Into<Option<ValueId>>) {
        self.set_indirect_tex(insn, value.into(), |tex| &mut tex.s_indirect_src);
    }

    fn set_indirect_tex(
        &mut self,
        insn: InsnId,
        value: Option<ValueId>,
        index: impl Fn(&mut Tex) -> &mut i8,
    ) {
        let end = self[insn].srcs.len();
        let Some(tex) = self[insn].tex_mut() else {
            return;
        };
        let index = index(&mut tex.tex);
        if *index < 0 {
            if value.is_none() {
                return;
            }
            *index = end as i8;
        }
        let p = *index as usize;
        self.set_src(insn, p, value);
        self[insn].srcs[p].used_as_ptr = value.is_some();
    }

    /// Lets an instruction run only under a condition.
    pub fn set_predicate(&mut self, insn: InsnId, cc: CondCode, value: impl Into<Option<ValueId>>) {
        let value = value.into();
        self[insn].cc = cc;
        let pred_src = usize::try_from(self[insn].pred_src).ok();
        if value.is_none() {
            if let Some(p) = pred_src {
                self.set_src(insn, p, None);
                self[insn].pred_src = -1;
            }
            return;
        }
        let p = pred_src.unwrap_or_else(|| self.free_src(insn));
        self[insn].pred_src = p as i8;
        self.set_src(insn, p, value);
    }

    /// Sets the result that gets the flags. The place `d` is only used if there was none.
    pub fn set_flags_def(&mut self, insn: InsnId, d: usize, value: impl Into<Option<ValueId>>) {
        let value = value.into();
        let old = usize::try_from(self[insn].flags_def).ok();
        if value.is_some() {
            let d = old.unwrap_or(d);
            self[insn].flags_def = d as i8;
            self.set_def(insn, d, value);
        } else if let Some(d) = old {
            self.set_def(insn, d, None);
            self[insn].flags_def = -1;
        }
    }

    pub fn set_flags_src(&mut self, insn: InsnId, s: usize, value: impl Into<Option<ValueId>>) {
        self[insn].flags_src = s as i8;
        self.set_src(insn, s, value);
    }

    /// Takes the indirect registers of an operand and the predicate away.
    pub fn take_extra_sources(&mut self, insn: InsnId, s: usize) -> [Option<ValueId>; 3] {
        let first = self[insn].indirect(s, 0);
        if first.is_some() {
            self.set_indirect(insn, s, 0, None);
        }
        let second = self[insn].indirect(s, 1);
        if second.is_some() {
            self.set_indirect(insn, s, 1, None);
        }
        let predicate = self[insn].predicate();
        if predicate.is_some() {
            self.set_predicate(insn, self[insn].cc, None);
        }
        [first, second, predicate]
    }

    /// Gives an instruction back what [`take_extra_sources`](Self::take_extra_sources) took.
    pub fn put_extra_sources(&mut self, insn: InsnId, s: usize, values: [Option<ValueId>; 3]) {
        let [first, second, predicate] = values;
        if first.is_some() {
            self.set_indirect(insn, s, 0, first);
        }
        if second.is_some() {
            self.set_indirect(insn, s, 1, second);
        }
        if predicate.is_some() {
            self.set_predicate(insn, self[insn].cc, predicate);
        }
    }

    /// The block of an instruction that is in one.
    pub(crate) fn block_of(&self, insn: InsnId) -> BlockId {
        self[insn].bb.expect("the instruction is not in a block")
    }

    /// Sets the first block of the program.
    pub fn set_entry(&mut self, bb: BlockId) {
        if self.func.cfg.root().is_none() {
            self.func.cfg.insert(bb);
        }
    }

    pub fn set_exit(&mut self, bb: BlockId) {
        self.func.cfg_exit.get_or_insert(bb);
    }

    /// Numbers all instructions in the order of the program and returns them in this order.
    pub fn order_instructions(&mut self) -> Vec<InsnId> {
        let mut order = Vec::new();
        for bb in self.func.cfg.cfg_order() {
            order.extend(self.block_insns(bb));
        }
        for (serial, &insn) in order.iter().enumerate() {
            self[insn].serial = serial as i32;
        }
        order
    }
}

/// A walk over all instructions of a program.
///
/// `visit_block` may break off the walk. `visit_insn` may skip the rest of the block, and it may
/// change the instructions in front of the next one, delete its own and insert others.
pub trait Pass {
    /// Runs before everything else. A break ends the pass.
    fn visit_function(&mut self, _prog: &mut Program) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_block(&mut self, _prog: &mut Program, _bb: BlockId) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_insn(&mut self, _prog: &mut Program, _insn: InsnId) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Visits the blocks in the order of the code if `ordered`, else in that of a depth-first
    /// search from the entry. `skip_phi` leaves out the phi functions.
    fn run(&mut self, prog: &mut Program, ordered: bool, skip_phi: bool) {
        if self.visit_function(prog).is_break() {
            return;
        }
        let order = if ordered {
            prog.func.cfg.cfg_order()
        } else {
            prog.func.cfg.dfs(true)
        };
        for bb in order {
            if self.visit_block(prog, bb).is_break() {
                break;
            }
            let mut next = if skip_phi {
                prog[bb].entry()
            } else {
                prog[bb].first()
            };
            while let Some(insn) = next {
                next = prog[insn].next();
                if self.visit_insn(prog, insn).is_break() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, EdgeKind};

    fn program() -> (Program, Builder) {
        let mut prog = Program::new(ProgInfo::new(Stage::Fragment, 3));
        let bb = prog.new_block();
        prog.set_entry(bb);
        prog.set_exit(bb);
        let mut bld = Builder::default();
        bld.set_block(bb, true);
        (prog, bld)
    }

    /// The instructions of a block from both ends.
    fn check_list(prog: &Program, bb: BlockId) -> Vec<Op> {
        let insns: Vec<_> = prog.block_insns(bb).collect();
        let back = std::iter::successors(prog[bb].exit(), |&insn| prog[insn].prev());
        assert!(insns.iter().rev().copied().eq(back));
        assert_eq!(insns.len(), prog[bb].insn_count() as usize);
        assert!(insns.iter().all(|&insn| prog[insn].bb() == Some(bb)));
        insns.iter().map(|&insn| prog[insn].op).collect()
    }

    #[test]
    fn blocks() {
        let (mut prog, mut bld) = program();
        let bb = bld.bb();
        let [a, b] = [bld.ssa_gpr(&mut prog), bld.ssa_gpr(&mut prog)];
        let one = bld.mk_imm(&mut prog, 1);
        assert_eq!(bld.mk_imm(&mut prog, 1), one);
        let mov = bld.mk_mov(&mut prog, a, one, DataType::U32);
        let add = bld.mk_op2(&mut prog, Op::Add, DataType::U32, b, a, one);
        let phi = prog.new_insn(Op::Phi, DataType::U32);
        prog.insert_tail(bb, phi);
        assert_eq!(check_list(&prog, bb), [Op::Phi, Op::Mov, Op::Add]);
        assert_eq!((prog[bb].phi(), prog[bb].entry()), (Some(phi), Some(mov)));

        prog.permute_adjacent(mov, add);
        assert_eq!(check_list(&prog, bb), [Op::Phi, Op::Add, Op::Mov]);
        prog.permute_adjacent(add, mov);
        let behind = prog.split_before(bb, Some(add), true);
        assert_eq!(check_list(&prog, bb), [Op::Phi, Op::Mov]);
        assert_eq!(check_list(&prog, behind), [Op::Add]);
        assert!(prog.func.cfg.outgoing(bb).eq([(behind, EdgeKind::Tree)]));
        assert_eq!(prog.order_instructions(), [phi, mov, add]);

        prog.delete_insn(phi);
        assert_eq!(check_list(&prog, bb), [Op::Mov]);
        assert_eq!(prog.new_insn(Op::Nop, DataType::None), phi);
    }

    #[test]
    fn operands() {
        let (mut prog, mut bld) = program();
        let [a, b, c, p] = std::array::from_fn(|_| bld.ssa_gpr(&mut prog));
        let imm = bld.mk_imm_f32(&mut prog, 2.0);
        bld.mk_mov(&mut prog, a, imm, DataType::F32);
        let add = bld.mk_op2(&mut prog, Op::Add, DataType::F32, b, a, c);
        prog[add].src_mut(0).mods = Modifier::NEG;
        prog.set_predicate(add, CondCode::P, p);
        prog.set_indirect(add, 1, 0, c);
        assert_eq!(prog[add].src_values().collect::<Vec<_>>(), [a, c, p, c]);
        assert_eq!(prog.src_immediate(add, 0).unwrap().f32(), -2.0);
        assert!(prog.src_immediate(add, 1).is_none());

        prog.swap_sources(add, 0, 1);
        assert_eq!(prog[add].src_ref(1).mods, Modifier::NEG);
        prog.move_sources(add, 1, 1);
        assert_eq!(prog[add].srcs().len(), 5);
        assert_eq!((prog[add].pred_src, prog[add].predicate()), (3, Some(p)));
        prog.move_sources(add, 2, -1);
        assert_eq!(prog[add].src_values().collect::<Vec<_>>(), [c, a, p, c]);

        let copy = prog.clone_insn_forward(add);
        assert_eq!(prog[a].ref_count(), 2);
        assert_ne!(prog[copy].def(0), Some(b));
        prog.replace_def(add, 0, a, Modifier::NONE, true);
        assert_eq!(prog.unique_insn(b), None);
        prog.delete_insn(add);
        assert_eq!(prog[a].ref_count(), 1);
        assert_eq!(prog[a].defs.len(), 1);
    }
}
