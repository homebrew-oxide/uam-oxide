// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! The text form of a [`Program`]. It has everything except the sets that some passes keep in the
//! blocks, so a pass can start from the text.

use uam_types::Stage;
use uam_types::text::{Cursor, Error, Item, List, Result, Writer, hex, number, parse};

use crate::graph::EdgeKind;
use crate::{
    Block, BlockId, CacheMode, CondCode, DataFile, DataType, DefRef, Extra, Flow, FlowTarget,
    ImgFormat, Insn, InsnId, Modifier, Op, ProgInfo, Program, RoundMode, Src, Storage, Tex,
    TexInsn, TexQuery, TexTarget, UseRef, Value, ValueId,
};

/// The number that a program type has in the text.
const STAGES: [Stage; 6] = [
    Stage::Vertex,
    Stage::TessCtrl,
    Stage::TessEval,
    Stage::Geometry,
    Stage::Fragment,
    Stage::Compute,
];

fn edge_name(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Tree => "tree",
        EdgeKind::Forward => "forward",
        EdgeKind::Back => "back",
        EdgeKind::Cross => "cross",
    }
}

struct Printer<'a> {
    prog: &'a Program,
    w: Writer,
}

impl Program {
    pub fn write(&self) -> String {
        let mut printer = Printer {
            prog: self,
            w: Writer::new(1),
        };
        printer.program();
        let mut text = printer.w.out;
        text.push('\n');
        text
    }

    /// Reads a program. The text does not have what the driver tells, so that is needed too.
    pub fn read(text: &str, driver: ProgInfo) -> Result<Self> {
        Reader {
            prog: Self::new(driver),
        }
        .program(&parse(text)?)
    }
}

impl Printer<'_> {
    fn program(&mut self) {
        let prog = self.prog;
        let w = &mut self.w;
        let stage = STAGES
            .iter()
            .position(|&stage| stage == prog.stage)
            .unwrap_or_default();
        w.open("program")
            .atom(format_args!("type={stage}"))
            .atom("main=F0");
        w.attr_unless("maxGPR", prog.max_gpr, -1);
        w.attr("tlsSize", prog.tls_size)
            .attr("binSize", prog.bin_size);
        w.attr("fp64", prog.fp64)
            .attr("fp64_rcprsq", prog.fp64_rcprsq);
        w.attr("int_divmod", prog.int_divmod)
            .attr("optLevel", prog.opt_level);
        w.line().open("funcs").atom(1).close();
        w.open("rvalues").atom(prog.rvalues.len()).close();
        for (i, value) in prog.rvalues.iter().enumerate() {
            self.w.line();
            self.rvalue(ValueId::rvalue(i as u32), value);
        }
        self.w.line();
        self.function();
        self.w.line().open("calls").close().close();
    }

    fn storage(&mut self, reg: &Storage) {
        self.w.atom(reg.file.name()).atom(reg.ty.name());
        self.w
            .atom(format_args!("size={}", reg.size))
            .attr("index", reg.file_index);
    }

    fn join_and_live(&mut self, id: ValueId, value: &Value) {
        if value.join != id {
            self.w.atom(format_args!("join={}", value.join));
        }
        if !value.live.is_empty() {
            self.w.open("live");
            for (begin, end) in value.live.ranges() {
                self.w.atom(format_args!("{begin}:{end}"));
            }
            self.w.close();
        }
    }

    fn rvalue(&mut self, id: ValueId, value: &Value) {
        let reg = &value.reg;
        if value.is_imm() {
            self.w.open("imm").atom(id);
            self.storage(reg);
            self.w.atom(format_args!("0x{:016x}", reg.u64()));
        } else {
            self.w.open("sym").atom(id);
            self.storage(reg);
            if reg.file == DataFile::SystemValue {
                self.w.atom(format_args!(
                    "sv={},{}",
                    reg.s32(),
                    (reg.u64() >> 32) as i32
                ));
            } else {
                self.w.attr("offset", reg.offset());
            }
            if let Some(base) = value.base {
                self.w.atom(format_args!("base={base}"));
            }
        }
        self.join_and_live(id, value);
        self.w.close();
    }

    fn lvalue(&mut self, id: ValueId, value: &Value) {
        self.w.open("lv").atom(id);
        self.storage(&value.reg);
        self.w.attr_unless("reg", value.reg.id(), -1);
        self.w
            .attr("mask", value.comp_mask)
            .attr("compound", value.compound);
        self.w.attr("ssa", value.ssa).attr("fixed", value.fixed_reg);
        self.w.attr("noSpill", value.no_spill);
        self.join_and_live(id, value);
        self.w.open("defs");
        for def in &value.defs {
            // -1 stands for a result that the instruction does not have any more.
            self.w
                .atom(format_args!("{}:{}", def.insn, def.index as i32));
        }
        self.w.close().close();
    }

    fn function(&mut self) {
        let func = &self.prog.func;
        let w = &mut self.w;
        w.open("func")
            .atom("F0")
            .string("MAIN")
            .atom("label=4294967295");
        if let Some(root) = func.cfg.root() {
            w.atom(format_args!("root={root}"));
        }
        if let Some(exit) = func.cfg_exit {
            w.atom(format_args!("exit={exit}"));
        }
        w.attr("loopNestingBound", func.loop_nesting_bound);
        w.attr("binPos", func.bin_pos)
            .attr("binSize", func.bin_size);
        w.attr("tlsBase", func.tls_base)
            .attr("tlsSize", func.tls_size);
        w.depth += 1;
        w.line().open("bbs").atom(self.prog.blocks.len()).close();
        w.open("insns").atom(self.prog.insns.len());
        for free in &self.prog.free_insns {
            w.atom(free.0);
        }
        w.close()
            .open("lvalues")
            .atom(self.prog.lvalues.len())
            .close();
        w.line()
            .open("ins")
            .close()
            .open("outs")
            .close()
            .open("clobbers");
        for value in &func.clobbers {
            w.atom(value);
        }
        w.close();
        if !func.order.is_empty() {
            w.open("order");
            for bb in &func.order {
                w.atom(bb);
            }
            w.close();
        }
        for (i, value) in self.prog.lvalues.iter().enumerate() {
            self.w.line();
            self.lvalue(ValueId::lvalue(i as u32), value);
        }
        for (i, block) in self.prog.blocks.iter().enumerate() {
            self.w.line();
            self.block(BlockId(i as u32), block);
        }
        self.w.line().open("loose");
        self.w.depth += 1;
        for (i, insn) in self.prog.insns.iter().enumerate() {
            if let Some(insn) = insn.as_ref().filter(|insn| insn.bb.is_none()) {
                self.w.line();
                self.insn(InsnId(i as u32), insn);
            }
        }
        self.w.depth -= 2;
        self.w.close().close();
    }

    fn edges(&mut self, kind: &str, edges: impl Iterator<Item = (BlockId, EdgeKind)>) {
        self.w.open(kind);
        for (bb, kind) in edges {
            self.w.atom(format_args!("{bb}:{}", edge_name(kind)));
        }
        self.w.close();
    }

    fn block(&mut self, id: BlockId, block: &Block) {
        let func = &self.prog.func;
        self.w.open("bb").atom(id);
        if block.explicit_cont {
            self.w.atom("explicitCont");
        }
        if let Some(join) = block.join_at {
            self.w.atom(format_args!("joinAt={join}"));
        }
        self.w
            .attr("binPos", block.bin_pos)
            .attr("binSize", block.bin_size);
        self.w.attr("tag", func.cfg.tag(id));
        self.edges("to", func.cfg.outgoing(id));
        self.edges("from", func.cfg.incident(id));
        if let Some(idom) = self.prog.idom(id) {
            self.w.atom(format_args!("idom={idom}"));
        }
        self.w.open("dom");
        for (bb, _) in func.dom_tree.outgoing(id) {
            self.w.atom(bb);
        }
        self.w.close().open("df");
        for bb in &block.df {
            self.w.atom(bb);
        }
        self.w.close();
        self.w.depth += 1;
        for insn in self.prog.block_insns(id) {
            self.w.line();
            self.insn(insn, &self.prog[insn]);
        }
        self.w.depth -= 1;
        self.w.close();
    }

    fn value(&mut self, value: Option<ValueId>) {
        match value {
            Some(value) => self.w.atom(value),
            None => self.w.atom("nil"),
        };
    }

    fn src(&mut self, src: &Src) {
        if src.mods.is_none() && src.indirect[0] < 0 && src.indirect[1] < 0 && !src.used_as_ptr {
            return self.value(src.value);
        }
        self.w.open("s");
        self.value(src.value);
        self.w.attr("mod", src.mods.0);
        self.w.attr_unless("ind0", src.indirect[0], -1);
        self.w.attr_unless("ind1", src.indirect[1], -1);
        self.w.attr("ptr", src.used_as_ptr).close();
    }

    fn insn(&mut self, id: InsnId, insn: &Insn) {
        let w = &mut self.w;
        w.open(id)
            .atom(insn.op.name().replace(' ', "_"))
            .atom(insn.d_type.name());
        if insn.s_type != insn.d_type {
            w.atom(format_args!("from={}", insn.s_type.name()));
        }
        w.attr("serial", insn.serial)
            .attr_unless("cc", insn.cc.0, CondCode::ALWAYS.0.into());
        w.attr("rnd", insn.rnd as u8)
            .attr("cache", insn.cache as u8);
        w.attr("subOp", insn.sub_op).attr("encSize", insn.enc_size);
        w.attr("saturate", insn.saturate)
            .attr("join", insn.join)
            .attr("fixed", insn.fixed);
        w.attr("terminator", insn.terminator)
            .attr("ftz", insn.ftz)
            .attr("dnz", insn.dnz);
        w.attr("ipa", insn.ipa)
            .attr_unless("lanes", insn.lanes, 0xf);
        w.attr("perPatch", insn.per_patch)
            .attr("exit", insn.exit)
            .attr("mask", insn.mask);
        w.attr("precise", insn.precise)
            .attr("postFactor", insn.post_factor);
        w.attr_unless("predSrc", insn.pred_src, -1);
        w.attr_unless("flagsDef", insn.flags_def, -1);
        w.attr_unless("flagsSrc", insn.flags_src, -1);
        if insn.sched != 0 {
            w.atom(format_args!("sched=0x{:x}", insn.sched));
        }
        w.open("d");
        for &def in &insn.defs {
            self.value(def);
        }
        self.w.close().open("s");
        for src in &insn.srcs {
            self.src(src);
        }
        self.w.close();
        match &insn.extra {
            Extra::None => {}
            Extra::Cmp(cc) => {
                self.w.open("cmp").atom(cc.0).close();
            }
            Extra::Tex(tex) => self.tex(tex),
            Extra::Flow(flow) => self.flow(flow),
        }
        self.w.close();
    }

    fn tex(&mut self, insn: &TexInsn) {
        let tex = &insn.tex;
        let w = &mut self.w;
        w.open("tex")
            .atom(format_args!("target={}", tex.target as u8));
        w.atom(format_args!("r={}", tex.r))
            .atom(format_args!("s={}", tex.s));
        w.attr_unless("rIndirectSrc", tex.r_indirect_src, -1);
        w.attr_unless("sIndirectSrc", tex.s_indirect_src, -1);
        w.atom(format_args!("mask={}", tex.mask))
            .attr("gatherComp", tex.gather_comp);
        w.attr("liveOnly", tex.live_only)
            .attr("levelZero", tex.level_zero);
        w.attr("derivAll", tex.deriv_all)
            .attr("bindless", tex.bindless);
        w.attr("useOffsets", tex.use_offsets)
            .attr("query", tex.query as u8);
        w.attr("scalar", tex.scalar);
        for (name, offset) in ["offset0", "offset1", "offset2"]
            .into_iter()
            .zip(tex.offset)
        {
            w.attr(name, offset);
        }
        if let Some(format) = tex.format {
            w.atom(format_args!("format={}", format as u8));
        }
        self.srcs("dPdx", &insn.dpdx);
        self.srcs("dPdy", &insn.dpdy);
        self.srcs("offsets", insn.offset.as_flattened());
        self.w.close();
    }

    fn srcs(&mut self, kind: &str, srcs: &[Src]) {
        if srcs.iter().any(|src| src.value.is_some()) {
            self.w.open(kind);
            for src in srcs {
                self.src(src);
            }
            self.w.close();
        }
    }

    fn flow(&mut self, flow: &Flow) {
        let w = &mut self.w;
        w.open("flow")
            .attr("allWarp", flow.all_warp)
            .attr("absolute", flow.absolute);
        w.attr("limit", flow.limit)
            .attr("builtin", flow.is_builtin());
        w.attr("indirect", flow.indirect);
        match flow.target {
            FlowTarget::None => w.atom("nil"),
            FlowTarget::Block(bb) => w.atom(bb),
            FlowTarget::Builtin(builtin) => w.atom(builtin),
        };
        w.close();
    }
}

struct Reader {
    prog: Program,
}

fn bad(what: &str, text: &str) -> Error {
    Error::new(format_args!("bad {what} {text:?}"))
}

/// Reads a number behind a letter and checks that it is below `limit`.
fn numbered(text: &str, letter: char, limit: usize) -> Result<u32> {
    text.strip_prefix(letter)
        .and_then(|digits| digits.parse().ok())
        .filter(|&id: &u32| (id as usize) < limit)
        .ok_or_else(|| bad("reference", text))
}

fn split(text: &str, separator: char) -> Result<(&str, &str)> {
    text.split_once(separator).ok_or_else(|| bad("pair", text))
}

fn numbered_enum<T>(list: &List<'_>, key: &str, from: impl Fn(u32) -> Option<T>) -> Result<T> {
    let value = list.attr(key, 0)?;
    from(value).ok_or_else(|| Error::new(format_args!("bad {key}={value}")))
}

/// More values than any shader has, so that a broken text does not ask for all memory.
const MAX_POOL: usize = 1 << 24;

fn pool(list: &List<'_>, kind: &str) -> Result<usize> {
    let size = list.expect(kind)?.cursor().number()?;
    if size > MAX_POOL {
        Err(Error::new(format_args!("({kind}) is too large")))
    } else {
        Ok(size)
    }
}

impl Reader {
    fn insn_id(&self, text: &str) -> Result<InsnId> {
        numbered(text, 'I', self.prog.insns.len()).map(InsnId)
    }

    fn block_id(&self, text: &str) -> Result<BlockId> {
        numbered(text, 'B', self.prog.blocks.len()).map(BlockId)
    }

    fn value_id(&self, text: &str) -> Result<ValueId> {
        if text.starts_with('%') {
            numbered(text, '%', self.prog.lvalues.len()).map(ValueId::lvalue)
        } else {
            numbered(text, '&', self.prog.rvalues.len()).map(ValueId::rvalue)
        }
    }

    fn program(mut self, list: &List<'_>) -> Result<Program> {
        if list.kind != "program" {
            return Err(Error::new(format_args!(
                "expected (program), found ({})",
                list.kind
            )));
        }
        let prog = &mut self.prog;
        prog.stage = numbered_enum(list, "type", |n| STAGES.get(n as usize).copied())?;
        prog.max_gpr = list.attr("maxGPR", -1)?;
        prog.tls_size = list.attr("tlsSize", 0)?;
        prog.bin_size = list.attr("binSize", 0)?;
        prog.fp64 = list.flag("fp64")?;
        prog.fp64_rcprsq = list.flag("fp64_rcprsq")?;
        prog.int_divmod = list.flag("int_divmod")?;
        prog.opt_level = list.attr("optLevel", 0)?;

        let func = list.expect("func")?;
        for _ in 0..pool(func, "bbs")? {
            prog.new_block();
        }
        let empty = |id| Value::new(id, Storage::default());
        let count = pool(list, "rvalues")? as u32;
        prog.rvalues = (0..count).map(ValueId::rvalue).map(empty).collect();
        let count = pool(func, "lvalues")? as u32;
        prog.lvalues = (0..count).map(ValueId::lvalue).map(empty).collect();
        prog.insns.resize(pool(func, "insns")?, None);

        for value in list.lists().filter(|l| matches!(l.kind, "sym" | "imm")) {
            self.rvalue(value)?;
        }
        self.function(func)?;
        Ok(self.prog)
    }

    fn storage(&self, list: &List<'_>, items: &mut Cursor<'_, '_>) -> Result<Storage> {
        let file = items.atom()?;
        let ty = items.atom()?;
        Ok(Storage {
            file: DataFile::from_name(file).ok_or_else(|| bad("file", file))?,
            ty: DataType::from_name(ty).ok_or_else(|| bad("type", ty))?,
            size: list.attr("size", 0)?,
            file_index: list.attr("index", 0)?,
            ..Storage::default()
        })
    }

    fn join_and_live(&mut self, id: ValueId, list: &List<'_>) -> Result<()> {
        if let Some(join) = list.text("join") {
            self.prog[id].join = self.value_id(join)?;
        }
        for range in list.find("live").into_iter().flat_map(List::atoms) {
            let (begin, end) = split(range, ':')?;
            self.prog[id].live.extend(number(begin)?, number(end)?);
        }
        Ok(())
    }

    fn rvalue(&mut self, list: &List<'_>) -> Result<()> {
        let mut items = list.cursor();
        let id = self.value_id(items.atom()?)?;
        let mut reg = self.storage(list, &mut items)?;
        if (list.kind == "imm") != (reg.file == DataFile::Immediate) || id.is_lvalue() {
            return Err(bad("value", list.kind));
        }
        if list.kind == "imm" {
            reg.set_u64(hex(items.atom()?)?);
        } else if let Some(sv) = list.text("sv") {
            let (sv, index) = split(sv, ',')?;
            let (sv, index) = (number::<i32>(sv)?, number::<i32>(index)?);
            reg.set_u64(u64::from(index as u32) << 32 | u64::from(sv as u32));
        } else {
            reg.set_offset(list.attr("offset", 0)?);
        }
        self.prog[id].reg = reg;
        self.prog[id].base = list
            .text("base")
            .map(|base| self.value_id(base))
            .transpose()?;
        self.join_and_live(id, list)
    }

    fn lvalue(&mut self, list: &List<'_>) -> Result<()> {
        let mut items = list.cursor();
        let id = self.value_id(items.atom()?)?;
        let mut reg = self.storage(list, &mut items)?;
        reg.set_id(list.attr("reg", -1)?);
        let mut defs = Vec::new();
        for def in list.expect("defs")?.atoms() {
            let (insn, index) = split(def, ':')?;
            defs.push(DefRef {
                insn: self.insn_id(insn)?,
                index: number::<i32>(index)? as u32,
            });
        }
        let value = &mut self.prog[id];
        value.reg = reg;
        value.defs = defs;
        value.comp_mask = list.attr("mask", 0)?;
        value.compound = list.flag("compound")?;
        value.ssa = list.flag("ssa")?;
        value.fixed_reg = list.flag("fixed")?;
        value.no_spill = list.flag("noSpill")?;
        self.join_and_live(id, list)
    }

    fn function(&mut self, list: &List<'_>) -> Result<()> {
        let root = list
            .text("root")
            .map(|root| self.block_id(root))
            .transpose()?;
        self.prog.func.cfg_exit = list
            .text("exit")
            .map(|exit| self.block_id(exit))
            .transpose()?;
        let func = &mut self.prog.func;
        func.loop_nesting_bound = list.attr("loopNestingBound", 0)?;
        func.bin_pos = list.attr("binPos", 0)?;
        func.bin_size = list.attr("binSize", 0)?;
        func.tls_base = list.attr("tlsBase", 0)?;
        func.tls_size = list.attr("tlsSize", 0)?;
        let clobbers = list
            .expect("clobbers")?
            .atoms()
            .map(|value| self.value_id(value));
        self.prog.func.clobbers = clobbers.collect::<Result<_>>()?;
        let order = list.find("order").into_iter().flat_map(List::atoms);
        self.prog.func.order = order.map(|bb| self.block_id(bb)).collect::<Result<_>>()?;

        for value in list.lists().filter(|l| l.kind == "lv") {
            self.lvalue(value)?;
        }
        if let Some(root) = root {
            self.prog.func.cfg.insert(root);
        }
        let blocks: Vec<_> = list.lists().filter(|l| l.kind == "bb").collect();
        let mut incoming = Vec::new();
        for &block in &blocks {
            incoming.push(self.block(block)?);
        }
        for (bb, edges) in incoming {
            if !self.prog.func.cfg.order_incident(bb, &edges) {
                return Err(Error::new(format_args!("edges to {bb} do not fit")));
            }
        }
        for insn in list.expect("loose")?.lists() {
            self.insn(insn)?;
        }
        for free in list.expect("insns")?.atoms().skip(1) {
            let id = InsnId(number(free)?);
            if self
                .prog
                .insns
                .get(id.0 as usize)
                .is_none_or(Option::is_some)
            {
                return Err(bad("free instruction", free));
            }
            self.prog.free_insns.push(id);
        }
        self.add_references();
        Ok(())
    }

    /// Reads a block and returns it with the order of the edges to it.
    fn block(&mut self, list: &List<'_>) -> Result<(BlockId, Vec<(BlockId, EdgeKind)>)> {
        let id = self.block_id(list.cursor().atom()?)?;
        let edges = |kind: &str| -> Result<Vec<(BlockId, EdgeKind)>> {
            let edge = |text| {
                let (bb, kind) = split(text, ':')?;
                let kind = match kind {
                    "tree" => EdgeKind::Tree,
                    "forward" => EdgeKind::Forward,
                    "back" => EdgeKind::Back,
                    "cross" => EdgeKind::Cross,
                    _ => return Err(bad("edge", text)),
                };
                Ok((self.block_id(bb)?, kind))
            };
            list.expect(kind)?.atoms().map(edge).collect()
        };
        let (to, from) = (edges("to")?, edges("from")?);
        let ids = |kind: &str| -> Result<Vec<BlockId>> {
            list.expect(kind)?
                .atoms()
                .map(|bb| self.block_id(bb))
                .collect()
        };
        let (dom, df) = (ids("dom")?, ids("df")?);
        let join_at = list
            .text("joinAt")
            .map(|join| self.insn_id(join))
            .transpose()?;

        let func = &mut self.prog.func;
        // A new edge gets in front of the others.
        for &(target, kind) in to.iter().rev() {
            func.cfg.attach(id, target, kind);
        }
        for &bb in dom.iter().rev() {
            func.dom_tree.attach(id, bb, EdgeKind::Tree);
        }
        func.cfg.set_tag(id, list.attr("tag", 0)?);
        let block = &mut self.prog[id];
        block.explicit_cont = list.atoms().any(|atom| atom == "explicitCont");
        block.join_at = join_at;
        block.bin_pos = list.attr("binPos", 0)?;
        block.bin_size = list.attr("binSize", 0)?;
        block.df = df;
        for insn in list.lists().filter(|l| l.kind.starts_with('I')) {
            let insn = self.insn(insn)?;
            self.prog.insert_tail(id, insn);
        }
        Ok((id, from))
    }

    fn insn(&mut self, list: &List<'_>) -> Result<InsnId> {
        let id = self.insn_id(list.kind)?;
        let mut items = list.cursor();
        let name = items.atom()?;
        let op = Op::from_name(name).or_else(|| Op::from_name(&name.replace('_', " ")));
        let op = op.ok_or_else(|| bad("operation", name))?;
        let ty = |name| DataType::from_name(name).ok_or_else(|| bad("type", name));
        let d_type = ty(items.atom()?)?;
        let sched = list.text("sched").map_or(Ok(0), hex)?;
        let defs = items.list()?.items.iter().map(|item| self.value(item));
        let defs = defs.collect::<Result<_>>()?;
        let srcs = items.list()?.items.iter().map(|item| self.src(item));
        let srcs = srcs.collect::<Result<_>>()?;
        let extra = match items.next() {
            None => Extra::None,
            Some(item) => match item.list()? {
                list if list.kind == "cmp" => Extra::Cmp(CondCode(list.cursor().number()?)),
                list if list.kind == "tex" => Extra::Tex(Box::new(self.tex(list)?)),
                list => Extra::Flow(self.flow(list)?),
            },
        };
        let slot = &mut self.prog.insns[id.0 as usize];
        if slot.is_some() {
            return Err(bad("second instruction", list.kind));
        }
        *slot = Some(Insn {
            s_type: list.text("from").map_or(Ok(d_type), ty)?,
            serial: list.attr("serial", 0)?,
            cc: CondCode(list.attr("cc", CondCode::ALWAYS.0)?),
            rnd: numbered_enum(list, "rnd", RoundMode::from_number)?,
            cache: numbered_enum(list, "cache", CacheMode::from_number)?,
            sub_op: list.attr("subOp", 0)?,
            enc_size: list.attr("encSize", 0)?,
            saturate: list.flag("saturate")?,
            join: list.flag("join")?,
            fixed: list.flag("fixed")?,
            terminator: list.flag("terminator")?,
            ftz: list.flag("ftz")?,
            dnz: list.flag("dnz")?,
            ipa: list.attr("ipa", 0)?,
            lanes: list.attr("lanes", 0xf)?,
            per_patch: list.flag("perPatch")?,
            exit: list.flag("exit")?,
            mask: list.attr("mask", 0)?,
            precise: list.flag("precise")?,
            post_factor: list.attr("postFactor", 0)?,
            pred_src: list.attr("predSrc", -1)?,
            flags_def: list.attr("flagsDef", -1)?,
            flags_src: list.attr("flagsSrc", -1)?,
            sched: sched as u32,
            extra,
            defs,
            srcs,
            ..Insn::new(op, d_type)
        });
        Ok(id)
    }

    fn value(&self, item: &Item<'_>) -> Result<Option<ValueId>> {
        item.some()
            .map(|item| self.value_id(item.atom()?))
            .transpose()
    }

    fn src(&self, item: &Item<'_>) -> Result<Src> {
        let Item::List(list) = item else {
            return Ok(Src {
                value: self.value(item)?,
                ..Src::default()
            });
        };
        Ok(Src {
            value: self.value(list.cursor().item()?)?,
            mods: Modifier(list.attr("mod", 0)?),
            indirect: [list.attr("ind0", -1)?, list.attr("ind1", -1)?],
            used_as_ptr: list.flag("ptr")?,
        })
    }

    fn tex(&self, list: &List<'_>) -> Result<TexInsn> {
        let format = list.text("format").map(number).transpose()?;
        let format = format.map(|format| {
            ImgFormat::from_number(format).ok_or_else(|| Error::new("unknown image format"))
        });
        let mut offset = [Src::default(); 12];
        self.srcs(list, "offsets", &mut offset)?;
        let mut insn = TexInsn {
            tex: Tex {
                target: numbered_enum(list, "target", TexTarget::from_number)?,
                r: list.attr("r", 0)?,
                s: list.attr("s", 0)?,
                r_indirect_src: list.attr("rIndirectSrc", -1)?,
                s_indirect_src: list.attr("sIndirectSrc", -1)?,
                mask: list.attr("mask", 0)?,
                gather_comp: list.attr("gatherComp", 0)?,
                live_only: list.flag("liveOnly")?,
                level_zero: list.flag("levelZero")?,
                deriv_all: list.flag("derivAll")?,
                bindless: list.flag("bindless")?,
                use_offsets: list.attr("useOffsets", 0)?,
                offset: [
                    list.attr("offset0", 0)?,
                    list.attr("offset1", 0)?,
                    list.attr("offset2", 0)?,
                ],
                query: numbered_enum(list, "query", TexQuery::from_number)?,
                format: format.transpose()?,
                scalar: list.flag("scalar")?,
            },
            ..TexInsn::default()
        };
        self.srcs(list, "dPdx", &mut insn.dpdx)?;
        self.srcs(list, "dPdy", &mut insn.dpdy)?;
        for (row, srcs) in insn.offset.iter_mut().zip(offset.as_chunks::<3>().0) {
            *row = *srcs;
        }
        Ok(insn)
    }

    fn srcs(&self, list: &List<'_>, kind: &str, srcs: &mut [Src]) -> Result<()> {
        let items = list.find(kind).into_iter().flat_map(|list| &list.items);
        for (src, item) in srcs.iter_mut().zip(items) {
            *src = self.src(item)?;
        }
        Ok(())
    }

    fn flow(&self, list: &List<'_>) -> Result<Flow> {
        let target = list.cursor().atom()?;
        let target = match target {
            "nil" => FlowTarget::None,
            _ if list.flag("builtin")? => FlowTarget::Builtin(number(target)?),
            _ => FlowTarget::Block(self.block_id(target)?),
        };
        Ok(Flow {
            target,
            all_warp: list.flag("allWarp")?,
            absolute: list.flag("absolute")?,
            limit: list.flag("limit")?,
            indirect: list.flag("indirect")?,
        })
    }

    /// Adds the lists of uses, and the definitions of values that are not registers.
    fn add_references(&mut self) {
        let mut uses = Vec::new();
        let mut defs = Vec::new();
        for (i, insn) in self.prog.insns.iter().enumerate() {
            let Some(insn) = insn else {
                continue;
            };
            let id = InsnId(i as u32);
            for (d, &def) in insn.defs.iter().enumerate() {
                if let Some(value) = def.filter(|value| !value.is_lvalue()) {
                    defs.push((
                        value,
                        DefRef {
                            insn: id,
                            index: d as u32,
                        },
                    ));
                }
            }
            let mut add = |src: &Src, place: UseRef| uses.extend(src.value.map(|v| (v, place)));
            for (s, src) in insn.srcs.iter().enumerate() {
                add(src, UseRef::Src(id, s as u32));
            }
            if let Extra::Tex(tex) = &insn.extra {
                for c in 0..3 {
                    add(&tex.dpdx[c], UseRef::DPdx(id, c as u32));
                    add(&tex.dpdy[c], UseRef::DPdy(id, c as u32));
                    for (n, offset) in tex.offset.iter().enumerate() {
                        add(&offset[c], UseRef::Offset(id, n as u32, c as u32));
                    }
                }
            }
        }
        for (value, def) in defs {
            self.prog[value].defs.push(def);
        }
        for (value, place) in uses {
            self.prog[value].uses.push(place);
        }
    }
}
