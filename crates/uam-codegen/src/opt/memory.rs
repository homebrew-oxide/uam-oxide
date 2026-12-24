// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Accesses to neighbouring memory.

use uam_nv50::{BlockId, DataFile, DataType, InsnId, Modifier, Op, Program, ValueId};
use uam_types::Stage;

use super::dead_code::set_address;

/// The memory that an instruction accesses.
#[derive(Clone, Copy, Debug)]
struct Access {
    insn: InsnId,
    address: [Option<ValueId>; 2],
    base: Option<ValueId>,
    offset: i32,
    file_index: i8,
    size: i32,
    /// Whether something reads what a store has written, so it has to stay.
    locked: bool,
}

/// Where an access starts compared to the end of a known one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Adjacent,
    Inside,
}

/// The accesses to one kind of memory in the order of the instructions.
#[derive(Clone, Debug, Default)]
struct Accesses {
    loads: Vec<Access>,
    stores: Vec<Access>,
}

struct Combiner<'p> {
    prog: &'p mut Program,
    /// By [`DataFile`].
    known: [Accesses; DataFile::SystemValue as usize + 1],
    /// Of the last access that was compared, as in the original.
    place: Place,
}

/// Combines loads and stores of neighbouring memory and removes repeated ones.
#[doc(alias = "MemoryOpt")]
pub(super) fn combine(prog: &mut Program) {
    for bb in prog.func.cfg.dfs(true) {
        for _ in 0..2 {
            let mut pass = Combiner {
                prog,
                known: Default::default(),
                place: Place::Adjacent,
            };
            pass.block(bb);
        }
    }
}

impl Access {
    fn new(prog: &Program, insn: InsnId) -> Self {
        let access = &prog[insn];
        let symbol = access.src(0).map(|symbol| &prog[symbol]);
        Self {
            insn,
            address: [access.indirect(0, 0), access.indirect(0, 1)],
            base: symbol.and_then(|symbol| symbol.base),
            offset: symbol.map_or(0, |symbol| symbol.reg.offset()),
            file_index: symbol.map_or(0, |symbol| symbol.reg.file_index),
            size: access.s_type.size() as i32,
            locked: false,
        }
    }

    fn end(&self) -> i32 {
        self.offset.wrapping_add(self.size)
    }

    fn overlaps(&self, other: &Self) -> bool {
        if self.file_index != other.file_index && self.address[1] == other.address[1] {
            return false;
        }
        if self.address[0].is_some() || other.address[0].is_some() {
            return self.base == other.base;
        }
        self.offset < other.end() && self.end() > other.offset
    }
}

/// How many of the values it takes to fill `size` bytes.
fn count_for(prog: &Program, values: impl Iterator<Item = ValueId>, size: i32) -> usize {
    let mut filled = 0;
    values
        .take_while(|&value| {
            let more = filled < size;
            filled += i32::from(prog[value].reg.size);
            more
        })
        .count()
}

impl Combiner<'_> {
    fn block(&mut self, bb: BlockId) {
        let mut next = self.prog[bb].entry();
        while let Some(insn) = next {
            next = self.prog[insn].next();
            match self.prog[insn].op {
                Op::Load | Op::Vfetch => {
                    if self.prog.is_dead(insn) {
                        self.prog.delete_insn(insn);
                    } else if self.is_plain(insn) {
                        self.load(insn);
                    }
                }
                Op::Store | Op::Export => {
                    if self.stores_nothing(insn) {
                        self.prog.delete_insn(insn);
                    } else if self.is_plain(insn) {
                        self.store(insn);
                    }
                }
                Op::Call | Op::Bar | Op::Membar => self.forget(&[
                    DataFile::MemoryLocal,
                    DataFile::MemoryGlobal,
                    DataFile::MemoryShared,
                    DataFile::ShaderOutput,
                ]),
                Op::Atom | Op::Cctl => match self.prog.src_file(insn, 0) {
                    DataFile::MemoryGlobal => self.forget(&[
                        DataFile::MemoryLocal,
                        DataFile::MemoryGlobal,
                        DataFile::MemoryShared,
                    ]),
                    file => self.forget(&[file]),
                },
                Op::Emit | Op::Restart => self.forget(&[DataFile::ShaderOutput]),
                _ => {}
            }
        }
    }

    fn is_plain(&self, insn: InsnId) -> bool {
        self.prog[insn].predicate().is_none() && !self.prog[insn].per_patch
    }

    /// Whether a store writes a value that was never set.
    fn stores_nothing(&self, insn: InsnId) -> bool {
        let origin = || super::origin(self.prog, insn, 1);
        self.prog[insn].d_type.size() == 4
            && self.prog.src_file(insn, 1) == DataFile::Gpr
            && origin().is_some_and(|origin| self.prog[origin].op == Op::Nop)
    }

    fn accesses(&mut self, insn: InsnId) -> &mut Accesses {
        &mut self.known[self.prog.src_file(insn, 0) as usize]
    }

    fn load(&mut self, insn: InsnId) {
        let file = self.prog.src_file(insn, 0);
        if matches!(file, DataFile::MemoryGlobal | DataFile::MemoryLocal)
            && let Some(store) = self.find(insn, false)
            && self.place == Place::Inside
            && self.load_from_store(insn, store)
        {
            return;
        }
        if let Some(at) = self.find(insn, true) {
            let replaced = match self.place {
                Place::Inside => self.load_from_load(insn, at),
                Place::Adjacent => self.combine_loads(insn, at),
            };
            if replaced {
                return;
            }
        }
        self.lock_stores(insn);
        let access = Access::new(self.prog, insn);
        self.accesses(insn).loads.push(access);
    }

    fn store(&mut self, insn: InsnId) {
        if let Some(at) = self.find(insn, false) {
            let replaced = match self.place {
                Place::Inside => {
                    self.store_over_store(insn, at);
                    true
                }
                Place::Adjacent => self.combine_stores(insn, at),
            };
            if replaced {
                return;
            }
        }
        self.forget_overlapping(insn);
        let access = Access::new(self.prog, insn);
        self.accesses(insn).stores.push(access);
    }

    #[doc(alias = "purgeRecords")]
    fn forget(&mut self, files: &[DataFile]) {
        for &file in files {
            self.known[file as usize] = Accesses::default();
        }
    }

    fn forget_overlapping(&mut self, insn: InsnId) {
        let access = Access::new(self.prog, insn);
        let known = self.accesses(insn);
        known.loads.retain(|known| !known.overlaps(&access));
        known.stores.retain(|known| !known.overlaps(&access));
    }

    #[doc(alias = "lockStores")]
    fn lock_stores(&mut self, insn: InsnId) {
        let access = Access::new(self.prog, insn);
        for store in &mut self.accesses(insn).stores {
            store.locked |= store.overlaps(&access);
        }
    }

    /// Finds a known access to the same or neighbouring memory, the last ones first.
    #[doc(alias = "findRecord")]
    fn find(&mut self, insn: InsnId, load: bool) -> Option<usize> {
        let new = Access::new(self.prog, insn);
        let is_store = matches!(self.prog[insn].op, Op::Store | Op::Export);
        let known = &self.known[self.prog.src_file(insn, 0) as usize];
        let known = if load { &known.loads } else { &known.stores };
        let mut found = None;
        for (at, old) in known.iter().enumerate().rev() {
            if old.locked && is_store
                || old.offset >> 4 != new.offset >> 4
                || old.address != new.address
                || old.file_index != new.file_index
            {
                continue;
            }
            if old.offset < new.offset {
                if old.end() < new.offset {
                    continue;
                }
                if old.end() > new.offset {
                    self.place = Place::Inside;
                    return Some(at);
                }
                self.place = Place::Adjacent;
                if old.offset & 7 == 0 {
                    found = Some(at);
                }
            } else if old.offset == new.offset {
                self.place = Place::Inside;
                if new.size <= old.size {
                    return Some(at);
                }
                if new.offset & 7 == 0 {
                    found = Some(at);
                }
            } else {
                self.place = Place::Adjacent;
                if new.offset & 7 == 0 && old.offset.wrapping_sub(new.size) <= new.offset {
                    found = Some(at);
                }
            }
        }
        found
    }

    fn is_access_supported(&self, insn: InsnId, size: i32) -> bool {
        let file = self.prog.src_file(insn, 0);
        file.is_access_supported(DataType::of_size(size as u32))
    }

    fn set_size(&mut self, insn: InsnId, size: i32) {
        if let Some(symbol) = self.prog[insn].src(0) {
            self.prog[symbol].reg.size = size as u8;
        }
        let ty = DataType::of_size(size as u32);
        self.prog[insn].set_type(ty, ty);
    }

    #[doc(alias = "combineLd")]
    fn combine_loads(&mut self, insn: InsnId, at: usize) -> bool {
        let new = Access::new(self.prog, insn);
        let old = self.accesses(insn).loads[at];
        let new_size = self.prog[insn].d_type.size() as i32;
        let size = old.size + new_size;
        let start = old.offset.min(new.offset);
        if !self.is_access_supported(insn, size)
            || size == 8 && start & 7 != 0
            || size == 12 && start & 15 != 0
            || self.prog.stage == Stage::Compute && old.address[0].is_some()
        {
            return false;
        }
        self.lock_stores(insn);
        let prog = &mut *self.prog;
        let old_count = count_for(prog, prog[old.insn].def_values(), old.size);
        let new_count = count_for(prog, prog[insn].def_values(), new_size);
        let first = if new.offset < old.offset {
            for d in (0..old_count).rev() {
                let def = prog[old.insn].def(d);
                prog.set_def(old.insn, d + new_count, def);
            }
            set_address(prog, old.insn, new.offset);
            0
        } else {
            old_count
        };
        for d in 0..new_count {
            let def = prog[insn].def(d);
            prog.set_def(old.insn, first + d, def);
        }
        self.set_size(old.insn, size);
        self.prog.delete_insn(insn);
        let old = &mut self.accesses(old.insn).loads[at];
        old.offset = start;
        old.size = size;
        true
    }

    #[doc(alias = "combineSt")]
    fn combine_stores(&mut self, insn: InsnId, at: usize) -> bool {
        let new = Access::new(self.prog, insn);
        let old = self.accesses(insn).stores[at];
        let new_size = self.prog[insn].d_type.size() as i32;
        let size = old.size + new_size;
        let start = old.offset.min(new.offset);
        // The number of the layer cannot be written together with what is behind it.
        let is_layer = self.prog.stage == Stage::Geometry
            && self.prog.src_file(insn, 0) == DataFile::ShaderOutput
            && old.address[0].is_none()
            && start == 0x60;
        if !self.is_access_supported(insn, size)
            || size == 8 && start & 7 != 0
            || self.prog.stage == Stage::Compute && old.address[0].is_some()
            || is_layer
        {
            return false;
        }
        self.forget_overlapping(insn);
        let prog = &mut *self.prog;
        let extra = prog.take_extra_sources(insn, 0);
        let new_values = stored(prog, insn, new_size);
        let old_values = stored(prog, old.insn, old.size);
        let (values, at) = if old.offset < new.offset {
            ([old_values, new_values].concat(), 0)
        } else {
            let first = new_values.len();
            (old_values, first)
        };
        for (s, &value) in values.iter().enumerate() {
            prog.set_src(insn, 1 + at + s, value);
        }
        if old.offset < new.offset {
            set_address(prog, insn, old.offset);
        }
        prog.put_extra_sources(insn, 0, extra);
        prog.delete_insn(old.insn);
        self.set_size(insn, size);
        // The combined store is forgotten when the two were taken for overlapping ones.
        let stores = &mut self.accesses(insn).stores;
        if let Some(known) = stores.iter_mut().find(|known| known.insn == old.insn) {
            known.insn = insn;
            known.offset = start;
            known.size = size;
        }
        true
    }

    /// Takes the results of a load from what a store has written.
    #[doc(alias = "replaceLdFromSt")]
    fn load_from_store(&mut self, insn: InsnId, at: usize) -> bool {
        let new = Access::new(self.prog, insn);
        let old = self.accesses(insn).stores[at];
        let prog = &mut *self.prog;
        let mut offset = old.offset;
        let mut s = 1;
        while offset != new.offset
            && let Some(value) = prog[old.insn].src(s)
        {
            offset += i32::from(prog[value].reg.size);
            s += 1;
        }
        if offset != new.offset {
            return false;
        }
        let mut d = 0;
        while let (Some(def), Some(value)) = (prog[insn].def(d), prog[old.insn].src(s + d)) {
            if prog[def].reg.size != prog[value].reg.size || !prog[value].in_file(DataFile::Gpr) {
                return false;
            }
            let mods = prog[old.insn].src_ref(s + d).mods;
            prog.replace_def(insn, d, value, mods, false);
            d += 1;
        }
        prog.remove(insn);
        true
    }

    #[doc(alias = "replaceLdFromLd")]
    fn load_from_load(&mut self, insn: InsnId, at: usize) -> bool {
        let new = Access::new(self.prog, insn);
        let old = self.accesses(insn).loads[at];
        let prog = &mut *self.prog;
        let mut offset = old.offset;
        let mut first = 0;
        while offset < new.offset
            && let Some(value) = prog[old.insn].def(first)
        {
            offset += i32::from(prog[value].reg.size);
            first += 1;
        }
        if offset != new.offset {
            return false;
        }
        let mut d = 0;
        while let (Some(def), Some(value)) = (prog[insn].def(d), prog[old.insn].def(first + d)) {
            if prog[def].reg.size != prog[value].reg.size {
                return false;
            }
            prog.replace_def(insn, d, value, Modifier::NONE, false);
            d += 1;
        }
        prog.delete_insn(insn);
        true
    }

    /// Replaces a store by one that writes all of its memory or a part of it.
    #[doc(alias = "replaceStFromSt")]
    fn store_over_store(&mut self, insn: InsnId, at: usize) {
        let new = Access::new(self.prog, insn);
        let old = self.accesses(insn).stores[at];
        let prog = &mut *self.prog;
        let end = new.offset + prog[insn].d_type.size() as i32;
        let old_end = old.offset + prog[old.insn].d_type.size() as i32;
        let size = end.max(old_end) - new.offset.min(old.offset);
        let extra = prog.take_extra_sources(insn, 0);
        let old_values = stored(prog, old.insn, old_end - old.offset);
        let mut offset = old.offset;
        let mut place = |value: &Option<ValueId>| {
            let start = offset;
            offset += value.map_or(0, |value| i32::from(prog[value].reg.size));
            start
        };
        let starts: Vec<i32> = old_values.iter().map(&mut place).collect();
        let behind = starts.partition_point(|&start| start < end);
        if old.offset < new.offset {
            let front = starts.partition_point(|&start| start < new.offset);
            let mut values = old_values[..front].to_vec();
            values.extend(prog[insn].src_values().skip(1).map(Some));
            values.extend(&old_values[behind.max(front)..]);
            for (s, value) in values.into_iter().enumerate() {
                prog.set_src(insn, 1 + s, value);
            }
            let symbol = prog[old.insn].src(0);
            prog.set_src(insn, 0, symbol);
        } else if old_end > end {
            let first = 1 + stored(prog, insn, end - new.offset).len();
            for (s, &value) in old_values[behind..].iter().enumerate() {
                prog.set_src(insn, first + s, value);
            }
        }
        prog.put_extra_sources(insn, 0, extra);
        prog.delete_insn(old.insn);
        let ty = DataType::of_size(size as u32);
        prog[insn].set_type(ty, ty);
        let offset = Access::new(self.prog, insn).offset;
        let known = &mut self.accesses(insn).stores[at];
        known.insn = insn;
        known.offset = offset;
        known.size = size;
    }
}

/// The values that a store writes to `size` bytes.
fn stored(prog: &Program, insn: InsnId, size: i32) -> Vec<Option<ValueId>> {
    let values = || prog[insn].src_values().skip(1);
    values()
        .take(count_for(prog, values(), size))
        .map(Some)
        .collect()
}
