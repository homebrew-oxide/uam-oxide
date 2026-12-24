// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{DataFile, DataType, InsnId, Interval, Op, Program, ValueId};

use super::registers::{Registers, bytes_to_id, id_to_bytes, id_to_units, units, units_to_id};
use super::spill;

/// Colors the graph of values that are live at the same time with registers.
///
/// Values that should get the same register are joined first. Then those with few neighbours are
/// taken out of the graph one after the other, as there is a register for them in any case, and
/// the others are taken out when nothing else is left. In the opposite order they get their
/// registers. If there is none left for a value, this inserts code that keeps it in memory and
/// returns `false`: then all has to be done again.
#[doc(alias = "GCRA")]
pub fn color(
    prog: &mut Program,
    insns: &[InsnId],
    regs: &mut Registers,
    stack_size: &mut u32,
) -> bool {
    let mut coloring = Coloring::new(prog, regs);
    coloring.prefer_registers();
    let done = coloring.join_values(insns) && coloring.build_graph(insns) && {
        coloring.weigh();
        coloring.simplify() && coloring.select(stack_size)
    };
    coloring.finish(done);
    done
}

/// A group of joined values, or one that was joined to another group.
#[doc(alias = "RIG_Node")]
#[derive(Default)]
struct Node {
    file: DataFile,
    /// The first register in units, -1 for none.
    reg: i32,
    /// The number of registers that the value needs.
    colors: u32,
    /// The end of the registers that it can have.
    max_reg: u16,
    /// How many registers the neighbours can take from this one.
    degree: u32,
    /// With a smaller degree there is always a free register.
    degree_limit: u16,
    weight: f32,
    /// The places where any value of the group is live.
    live: Interval,
    /// A group whose register this one would like to have.
    preferred: Option<usize>,
    /// The neighbours, the newest one at the end, separately for both directions.
    outgoing: Vec<u32>,
    incoming: Vec<u32>,
}

impl Node {
    fn new(prog: &Program, regs: &Registers, value: ValueId) -> Self {
        let reg = &prog[value].reg;
        let colors = units(reg);
        let max_reg = regs.size(reg.file) as u16;
        Self {
            file: reg.file,
            reg: if reg.id() >= 0 { id_to_units(reg) } else { -1 },
            colors,
            max_reg,
            degree_limit: max_reg
                .wrapping_sub(degree_from(1, colors) as u16)
                .wrapping_add(1),
            weight: f32::INFINITY,
            live: prog[value].live.clone(),
            ..Self::default()
        }
    }

    fn neighbours(&self) -> impl Iterator<Item = usize> + '_ {
        let newest_first = self.outgoing.iter().rev().chain(self.incoming.iter().rev());
        newest_first.map(|&node| node as usize)
    }

    fn is_simple(&self) -> bool {
        self.degree < self.degree_limit.into()
    }

    /// A bit for each register that a group with a register takes, from a multiple of 8 on.
    #[doc(alias = "getCompMask")]
    fn mask(&self) -> u8 {
        (((1 << self.colors) - 1) << (self.reg & 7)) as u8
    }
}

/// How many aligned places a neighbour with `other` colors can take from a value with `own` ones.
#[doc(alias = "RelDegree")]
fn degree_from(other: u32, own: u32) -> u32 {
    if own == 0 {
        0
    } else {
        other.next_multiple_of(own)
    }
}

/// The lists of nodes that are still in the graph. A node is in one of them at most.
struct Lists {
    /// The neighbours of each node in its list. The heads are behind the nodes.
    links: Vec<Link>,
}

#[derive(Clone, Copy)]
struct Link {
    next: usize,
    prev: usize,
}

/// Nodes that are simple, those that are simple and wide, and the others.
const LISTS: usize = 3;
const COMPLEX: usize = 2;

impl Lists {
    fn new(nodes: usize) -> Self {
        let links = (0..nodes + LISTS).map(|at| Link { next: at, prev: at });
        Self {
            links: links.collect(),
        }
    }

    fn head(&self, list: usize) -> usize {
        self.links.len() - LISTS + list
    }

    fn insert_between(&mut self, prev: usize, next: usize, node: usize) {
        self.links[node] = Link { next, prev };
        self.links[prev].next = node;
        self.links[next].prev = node;
    }

    fn push_front(&mut self, list: usize, node: usize) {
        let head = self.head(list);
        self.insert_between(head, self.links[head].next, node);
    }

    fn push_back(&mut self, list: usize, node: usize) {
        let head = self.head(list);
        self.insert_between(self.links[head].prev, head, node);
    }

    fn contains(&self, node: usize) -> bool {
        self.links[node].next != node
    }

    fn remove(&mut self, node: usize) {
        let Link { next, prev } = self.links[node];
        self.links[prev].next = next;
        self.links[next].prev = prev;
        self.links[node] = Link {
            next: node,
            prev: node,
        };
    }

    fn iter(&self, list: usize) -> impl Iterator<Item = usize> + '_ {
        let head = self.head(list);
        let next = move |at: usize| Some(self.links[at].next).filter(|&next| next != head);
        std::iter::successors(next(head), move |&at| next(at))
    }

    fn first(&self, list: usize) -> Option<usize> {
        self.iter(list).next()
    }
}

struct Coloring<'a> {
    prog: &'a mut Program,
    regs: &'a mut Registers,
    /// The node of each register value.
    nodes: Vec<Node>,
    lists: Lists,
    /// The nodes that were taken out of the graph.
    stack: Vec<usize>,
    merges: Vec<InsnId>,
    splits: Vec<InsnId>,
}

fn node_of(value: ValueId) -> usize {
    value.number() as usize
}

impl<'a> Coloring<'a> {
    fn new(prog: &'a mut Program, regs: &'a mut Registers) -> Self {
        for value in prog.lvalues() {
            let value = &mut prog[value];
            if value.reg.id() >= 0 {
                value.no_spill = true;
                value.fixed_reg = true;
            }
        }
        let nodes: Vec<_> = prog
            .lvalues()
            .map(|value| Node::new(prog, regs, value))
            .collect();
        Self {
            lists: Lists::new(nodes.len()),
            prog,
            regs,
            nodes,
            stack: Vec::new(),
            merges: Vec::new(),
            splits: Vec::new(),
        }
    }

    /// A multiplication with an immediate and an addition is only one instruction if the result
    /// goes to the register of the value that is added.
    fn prefer_registers(&mut self) {
        for value in self.prog.lvalues() {
            let Some(insn) = self.prog[value].insn() else {
                continue;
            };
            let all_gpr = (0..3).all(|s| self.prog.src_file(insn, s) == DataFile::Gpr);
            let added = self.prog[insn].src(2);
            if self.prog[value].in_file(DataFile::Gpr)
                && matches!(self.prog[insn].op, Op::Mad | Op::Fma | Op::Sad)
                && all_gpr
                && self.prog[insn].d_type == DataType::F32
                && (0..2).any(|s| self.prog.src_immediate(insn, s).is_some())
            {
                self.nodes[node_of(value)].preferred = added.map(node_of);
            }
        }
    }

    #[doc(alias = "coalesce")]
    fn join_values(&mut self, insns: &[InsnId]) -> bool {
        self.join_phis(insns) && {
            self.join_parts(insns);
            self.join_moves(insns);
            true
        }
    }

    fn join_phis(&mut self, insns: &[InsnId]) -> bool {
        for &insn in insns {
            if self.prog[insn].op != Op::Phi {
                continue;
            }
            let Some(def) = self.prog[insn].def(0) else {
                continue;
            };
            let srcs: Vec<_> = self.prog[insn].src_values().collect();
            if !srcs.into_iter().all(|src| self.join(def, src, false)) {
                return false;
            }
        }
        true
    }

    fn join_parts(&mut self, insns: &[InsnId]) {
        for &id in insns {
            let insn = &self.prog[id];
            let is_split = insn.op == Op::Split;
            let (whole, parts): (_, Vec<_>) = match insn.op {
                Op::Union | Op::Merge => (insn.def(0), insn.src_values().collect()),
                Op::Split => (insn.src(0), insn.def_values().collect()),
                _ => continue,
            };
            let op = insn.op;
            let Some(whole) = whole else {
                continue;
            };
            for &part in &parts {
                self.join(whole, part, true);
            }
            if is_split {
                self.splits.push(id);
            } else if op == Op::Merge {
                self.merges.push(id);
            }
            if is_split || op == Op::Merge && parts.len() > 1 {
                self.make_compound(whole, &parts);
            }
        }
    }

    fn join_moves(&mut self, insns: &[InsnId]) {
        for &insn in insns {
            if self.prog[insn].op != Op::Mov {
                continue;
            }
            let (Some(def), Some(src)) = (self.prog[insn].def(0), self.prog[insn].src(0)) else {
                continue;
            };
            let user = self.prog[def].uses().first().and_then(|place| place.insn());
            if user.is_some_and(|user| self.prog[user].op == Op::Merge) {
                continue;
            }
            let from = self.prog.unique_insn(src);
            if from.is_some_and(|from| !self.prog[from].constrained_defs())
                && self.join(def, src, false)
            {
                self.copy_compound(src, def);
            }
        }
    }

    /// Lets two values get the same register, if that is possible or `force` is set.
    #[doc(alias = "coalesceValues")]
    fn join(&mut self, dst: ValueId, src: ValueId, force: bool) -> bool {
        let prog = &mut *self.prog;
        let (dst_join, src_join) = (prog[dst].join, prog[src].join);
        let (rep, value) = if !force && prog[src_join].reg.id() >= 0 {
            (src_join, dst_join)
        } else {
            (dst_join, src_join)
        };
        let (rep_node, value_node) = (node_of(rep), node_of(value));
        let (rep_id, value_id) = (prog[rep].reg.id(), prog[value].reg.id());
        if !force {
            let live = &self.nodes[value_node].live;
            if prog[src].reg.file != prog[dst].reg.file || prog[src].reg.size != prog[dst].reg.size
            {
                return false;
            }
            if rep_id >= 0 && rep_id != value_id {
                let is_taken = |reg| prog.interferes(reg, rep) && prog[reg].live.overlaps(live);
                if value_id >= 0 || prog.lvalues().any(is_taken) {
                    return false;
                }
            }
            if self.nodes[rep_node].live.overlaps(live) {
                return false;
            }
        }
        let defs = prog[value].defs.clone();
        for &def in &defs {
            if let Some(joined) = prog.def_value(def) {
                prog[joined].join = rep;
            }
        }
        prog[rep].defs.extend(defs);
        let mut live = std::mem::take(&mut self.nodes[value_node].live);
        let (limit, max_reg) = (
            self.nodes[value_node].degree_limit,
            self.nodes[value_node].max_reg,
        );
        let node = &mut self.nodes[rep_node];
        node.live.unify(&mut live);
        node.degree_limit = node.degree_limit.min(limit);
        node.max_reg = node.max_reg.min(max_reg);
        true
    }

    /// Notes which registers of a wide value its parts have, so that a part does not get in the way
    /// of another one.
    #[doc(alias = "makeCompound")]
    fn make_compound(&mut self, whole: ValueId, parts: &[ValueId]) {
        let size = self.nodes[node_of(whole)].colors;
        let value = &mut self.prog[whole];
        if !value.compound {
            value.comp_mask = 0xff;
        }
        value.compound = true;
        let mut base = 0;
        for &part in parts {
            let colors = self.nodes[node_of(part)].colors;
            let value = &mut self.prog[part];
            value.compound = true;
            if value.comp_mask == 0 {
                value.comp_mask = 0xff;
            }
            value.comp_mask &= component_mask(size, base, colors);
            base += colors;
        }
    }

    /// If only one of two joined values is part of a wide one, the other one becomes a part of it
    /// too.
    #[doc(alias = "copyCompound")]
    fn copy_compound(&mut self, dst: ValueId, src: ValueId) {
        let (dst, src) = if self.prog[dst].compound && !self.prog[src].compound {
            (src, dst)
        } else {
            (dst, src)
        };
        self.prog[dst].compound = self.prog[src].compound;
        self.prog[dst].comp_mask = self.prog[src].comp_mask;
    }

    /// Connects the nodes that are live at the same time. Returns `false` if there are so many
    /// that the graph would fill the memory.
    #[doc(alias = "buildRIG")]
    fn build_graph(&mut self, insns: &[InsnId]) -> bool {
        /// The original needs more than four gigabytes for this many.
        const MAX_EDGES: usize = 1 << 26;
        let mut edges = 0;
        let mut values = Vec::new();
        for &insn in insns {
            let defs = self.prog[insn].def_values();
            values.extend(
                defs.filter(|&def| self.prog[def].join == def)
                    .map(node_of)
                    .filter(|&node| !self.nodes[node].live.is_empty()),
            );
        }
        values.sort_by_key(|&node| self.nodes[node].live.begin());

        let mut active: Vec<usize> = Vec::new();
        for current in values {
            let begin = self.nodes[current].live.begin();
            active.retain(|&node| self.nodes[node].live.end() > begin);
            for &node in &active {
                if self.nodes[node].file == self.nodes[current].file
                    && self.nodes[node].live.overlaps(&self.nodes[current].live)
                {
                    self.add_interference(current, node);
                    edges += 1;
                }
            }
            if edges > MAX_EDGES {
                return false;
            }
            active.push(current);
        }
        true
    }

    #[doc(alias = "addInterference")]
    fn add_interference(&mut self, a: usize, b: usize) {
        let (colors_a, colors_b) = (self.nodes[a].colors, self.nodes[b].colors);
        self.nodes[a].degree += degree_from(colors_b, colors_a);
        self.nodes[b].degree += degree_from(colors_a, colors_b);
        self.nodes[a].outgoing.push(b as u32);
        self.nodes[b].incoming.push(a as u32);
    }

    /// Finds out how expensive it is to move each value to memory and sorts them into the lists.
    #[doc(alias = "calculateSpillWeights")]
    fn weigh(&mut self) {
        for value in self.prog.lvalues() {
            let at = node_of(value);
            let node = &mut self.nodes[at];
            if node.colors == 0 || node.live.is_empty() {
                continue;
            }
            if node.reg >= 0 {
                self.regs.occupy(node.file, node.reg, node.colors);
                continue;
            }
            let value = &self.prog[value];
            if !value.no_spill {
                let written = value
                    .defs
                    .iter()
                    .filter_map(|&def| self.prog.def_value(def));
                let uses: usize = written.map(|value| self.prog[value].ref_count()).sum();
                node.weight = uses as f32 * uses as f32 / node.live.extent() as f32;
            }
            let list = if node.is_simple() {
                usize::from(value.reg.size > 4)
            } else {
                COMPLEX
            };
            self.lists.push_front(list, at);
        }
    }

    /// Takes all nodes out of the graph. Returns `false` if there is a node that would have to go
    /// to memory, but cannot.
    fn simplify(&mut self) -> bool {
        loop {
            while let Some(node) = self.lists.first(0) {
                self.take_out(node);
            }
            if let Some(node) = self.lists.first(1) {
                self.take_out(node);
                continue;
            }
            let mut candidates = self.lists.iter(COMPLEX);
            let Some(mut best) = candidates.next() else {
                return true;
            };
            let score = |node: &Node| node.weight / node.degree as f32;
            let mut best_score = score(&self.nodes[best]);
            // The value with the lowest limit gets its register first, so it is taken out last.
            for at in candidates {
                let node = &self.nodes[at];
                if score(node) < best_score || node.max_reg > self.nodes[best].max_reg {
                    best = at;
                    best_score = score(node);
                }
            }
            if best_score.is_infinite() {
                return false;
            }
            self.take_out(best);
        }
    }

    #[doc(alias = "simplifyNode")]
    fn take_out(&mut self, at: usize) {
        let colors = self.nodes[at].colors;
        let neighbours: Vec<_> = self.nodes[at].neighbours().collect();
        for neighbour in neighbours {
            let node = &mut self.nodes[neighbour];
            let was_simple = node.is_simple();
            node.degree = node.degree.wrapping_sub(degree_from(colors, node.colors));
            if !was_simple && node.is_simple() && self.lists.contains(neighbour) {
                let size = self.prog[ValueId::lvalue(neighbour as u32)].reg.size;
                self.lists.remove(neighbour);
                self.lists.push_back(usize::from(size > 4), neighbour);
            }
        }
        self.lists.remove(at);
        self.stack.push(at);
    }

    /// Gives each node a register, the last one that was taken out first.
    #[doc(alias = "selectRegisters")]
    fn select(&mut self, stack_size: &mut u32) -> bool {
        let mut without_register = Vec::new();
        while let Some(at) = self.stack.pop() {
            self.regs.free_all(self.nodes[at].file);
            for neighbour in self.nodes[at].neighbours() {
                occupy(self.prog, self.regs, &self.nodes, at, neighbour);
            }
            let Node {
                file,
                colors,
                max_reg,
                preferred,
                ..
            } = self.nodes[at];
            if let Some(preferred) = preferred
                && self.nodes[preferred].reg >= 0
                && self
                    .regs
                    .try_occupy(file, self.nodes[preferred].reg, colors)
            {
                self.nodes[at].reg = self.nodes[preferred].reg;
                continue;
            }
            let value = ValueId::lvalue(at as u32);
            if let Some(reg) = self.regs.assign(file, colors, max_reg.into()) {
                self.nodes[at].reg = reg;
                self.prog[value].comp_mask = self.nodes[at].mask();
            } else {
                let size = self.prog[value].reg.size;
                let slot = (self.prog[value].in_file(DataFile::Gpr))
                    .then(|| spill::new_slot(self.prog, stack_size, size));
                without_register.push((value, slot));
            }
        }
        if !without_register.is_empty() {
            self.regs.free_all(DataFile::Gpr);
            self.regs.forget_max(DataFile::Gpr);
            spill::insert_code(self.prog, &without_register);
            return false;
        }
        for value in self.prog.lvalues() {
            let node = &self.nodes[node_of(value)];
            if node.reg >= 0 && node.colors > 0 {
                let reg = &mut self.prog[value].reg;
                reg.set_id(units_to_id(reg, node.reg));
            }
        }
        self.prog.max_gpr = self.prog.max_gpr.max(self.regs.max(DataFile::Gpr));
        true
    }

    #[doc(alias = "cleanup")]
    fn finish(self, done: bool) {
        let prog = self.prog;
        for id in prog.lvalues() {
            let value = &mut prog[id];
            value.live.clear();
            value.compound = false;
            value.comp_mask = 0;
            let join = value.join;
            if join == id {
                continue;
            }
            if done {
                let reg = prog[join].reg.id();
                prog[id].reg.set_id(reg);
            } else {
                for def in prog[id].defs.clone() {
                    prog[join].defs.retain(|&other| other != def);
                }
                prog[id].join = id;
            }
        }
        if done {
            resolve_splits(prog, &self.splits);
            resolve_merges(prog, &self.merges);
        }
    }
}

/// The registers of a part with `size` colors at `base` in a value with `whole` colors, for all
/// places where the wide value can start.
#[doc(alias = "makeCompMask")]
fn component_mask(whole: u32, base: u32, size: u32) -> u8 {
    let mask = ((1u32 << size) - 1) << base;
    let mask = match whole {
        1 => 0xff,
        2 => mask * 0x55,
        3 | 4 => mask * 0x11,
        _ => mask,
    };
    mask as u8
}

/// Marks the registers of a neighbour that a node cannot have.
#[doc(alias = "checkInterference")]
fn occupy(prog: &Program, regs: &mut Registers, nodes: &[Node], at: usize, neighbour: usize) {
    let (file, other) = (nodes[at].file, &nodes[neighbour]);
    if other.reg < 0 {
        return;
    }
    let value_a = &prog[ValueId::lvalue(at as u32)];
    let value_b = &prog[ValueId::lvalue(neighbour as u32)];
    if !value_a.compound && !value_b.compound {
        regs.occupy(file, other.reg, other.colors);
        return;
    }
    // Parts of wide values can share a register range if they are not live at the same time.
    let written_b: Vec<_> = (value_b.defs.iter())
        .filter_map(|&def| prog.def_value(def))
        .collect();
    for a in value_a.defs.iter().filter_map(|&def| prog.def_value(def)) {
        let a = &prog[a];
        for &b in &written_b {
            let b = &prog[b];
            if !a.live.overlaps(&b.live) {
                continue;
            }
            let mut mask = if a.compound { a.comp_mask } else { 0xff };
            mask &= if b.compound {
                b.comp_mask & value_b.comp_mask
            } else {
                other.mask()
            };
            if mask != 0 {
                regs.occupy_mask(file, other.reg & !7, mask);
            }
        }
    }
}

/// Gives the results of each split their part of the register.
#[doc(alias = "resolveSplitsAndMerges")]
fn resolve_splits(prog: &mut Program, splits: &[InsnId]) {
    for &split in splits {
        let Some(whole) = prog[split].src(0) else {
            continue;
        };
        let mut bytes = id_to_bytes(&prog[whole].reg);
        let parts: Vec<_> = prog[split].def_values().collect();
        for part in parts {
            let value = &mut prog[part];
            value.reg.set_id(bytes_to_id(&value.reg, bytes));
            value.join = part;
            bytes = bytes.wrapping_add(value.reg.size.into());
        }
    }
}

/// Gives the operands of each merge their part of the register, also through a phi function.
fn resolve_merges(prog: &mut Program, merges: &[InsnId]) {
    for &merge in merges {
        let Some(whole) = prog[merge].def(0) else {
            continue;
        };
        let mut bytes = id_to_bytes(&prog[whole].reg);
        let parts: Vec<_> = prog[merge].src_values().collect();
        for part in parts {
            let value = &mut prog[part];
            let id = bytes_to_id(&value.reg, bytes);
            value.reg.set_id(id);
            value.join = part;
            bytes = bytes.wrapping_add(value.reg.size.into());
            let Some(insn) = prog[part].insn() else {
                continue;
            };
            if matches!(prog[insn].op, Op::Phi | Op::Union) {
                let srcs: Vec<_> = prog[insn].src_values().collect();
                for src in srcs {
                    prog[src].join = part;
                    prog[src].reg.set_id(id);
                }
            }
        }
    }
}
