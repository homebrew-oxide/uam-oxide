// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::collections::BTreeSet;

use uam_nv50::{DataFile, DataType, InsnId, Op, Program, UseRef, ValueId};

/// Makes a new place in local memory at the end of the stack.
///
/// The original looks for a free slot that it can use again, but starts behind the last one.
#[doc(alias = "assignSlot")]
pub fn new_slot(prog: &mut Program, stack_size: &mut u32, size: u8) -> ValueId {
    let offset = stack_size.next_multiple_of(size.into());
    *stack_size = offset + u32::from(size);
    let slot = prog.new_symbol(DataFile::MemoryLocal, 0);
    let address = offset + prog.func.tls_base;
    let reg = &mut prog[slot].reg;
    reg.set_offset(address as i32);
    reg.size = size;
    slot
}

/// Moves values to their slot or, without one, to general purpose registers.
///
/// Each instruction that reads such a value gets a new register that is loaded in front of it, and
/// each definition is stored right behind the instruction.
#[doc(alias = "SpillCodeInserter::run")]
pub fn insert_code(prog: &mut Program, values: &[(ValueId, Option<ValueId>)]) {
    for &(value, memory) in values {
        // An instruction can have several results that are all in memory, like a split.
        let mut dead = BTreeSet::new();
        let mut next = 0;
        while let Some(&def) = prog[value].defs.get(next) {
            let slot = memory.unwrap_or_else(|| prog.new_lvalue(DataFile::Gpr));
            let Some(written) = prog.def_value(def) else {
                next += 1;
                continue;
            };
            unspill_uses(prog, written, slot, memory.is_some());
            if !prog[def.insn].is_pseudo() {
                spill(prog, def.insn, slot, written);
                next += 1;
                continue;
            }
            prog[value].defs.remove(next);
            if memory.is_some() {
                dead.insert(def.insn);
            } else {
                prog.set_def(def.insn, 0, slot);
            }
        }
        if !dead.is_empty() {
            // Values that were joined in the last attempt can still have definitions of others. The
            // original keeps them, so they point to memory that is free.
            for value in prog.lvalues() {
                prog[value].defs.retain(|def| !dead.contains(&def.insn));
            }
        }
        for insn in dead {
            prog.delete_insn(insn);
        }
    }
}

fn unspill_uses(prog: &mut Program, value: ValueId, slot: ValueId, in_memory: bool) {
    let with_insn = |&place: &UseRef| {
        let insn = place.insn()?;
        Some((prog[insn].bb()?, prog[insn].serial, insn, place))
    };
    let mut uses: Vec<_> = prog[value].uses().iter().filter_map(with_insn).collect();
    uses.sort_by_key(|&(bb, serial, ..)| (bb, serial));

    let mut last = None;
    let mut loaded = slot;
    for (_, _, insn, place) in uses {
        if prog[insn].is_pseudo() {
            last = None;
            set_use(prog, place, (!in_memory).then_some(slot));
            continue;
        }
        // Two instructions in a row share the register.
        let shared = last.is_some_and(|last| insn == last || prog[last].next() == Some(insn));
        if !shared {
            loaded = unspill(prog, insn, value, slot);
        }
        last = Some(insn);
        set_use(prog, place, Some(loaded));
    }
}

fn set_use(prog: &mut Program, place: UseRef, value: Option<ValueId>) {
    match place {
        UseRef::Src(insn, s) => prog.set_src(insn, s as usize, value),
        UseRef::DPdx(insn, c) => prog.set_dpdx(insn, c as usize, value),
        UseRef::DPdy(insn, c) => prog.set_dpdy(insn, c as usize, value),
        UseRef::Offset(insn, n, c) => prog.set_offset(insn, n as usize, c as usize, value),
    }
}

/// The part of a slot for a component of a wide register.
#[doc(alias = "offsetSlot")]
fn part_of_slot(prog: &mut Program, slot: ValueId, value: ValueId) -> ValueId {
    let (mask, size) = (prog[value].comp_mask, prog[value].reg.size);
    if !prog[value].compound || mask & 1 != 0 {
        return slot;
    }
    let part = prog.clone_value(slot);
    let reg = &mut prog[part].reg;
    reg.set_offset(reg.offset() + mask.trailing_zeros() as i32 * i32::from(size));
    reg.size = size;
    part
}

/// Word `n` of a slot.
fn word_of_slot(prog: &mut Program, slot: ValueId, n: i32) -> ValueId {
    let word = prog.clone_value(slot);
    let reg = &mut prog[word].reg;
    reg.size = 4;
    reg.set_offset(reg.offset() + 4 * n);
    word
}

fn spill(prog: &mut Program, insn: InsnId, slot: ValueId, value: ValueId) {
    let size = prog[value].reg.size;
    let ty = DataType::of_size(size.into());
    let slot = part_of_slot(prog, slot, value);
    if !prog[slot].in_file(DataFile::MemoryLocal) {
        let cvt = prog.new_insn(Op::Cvt, ty);
        prog.set_def(cvt, 0, slot);
        prog.set_src(cvt, 0, value);
        if prog[value].in_file(DataFile::Flags) {
            prog[cvt].flags_src = 0;
        }
        prog.insert_after(insn, cvt);
        return;
    }
    prog[value].no_spill = true;
    if ty != DataType::B96 {
        let store = prog.new_insn(Op::Store, ty);
        prog.set_src(store, 0, slot);
        prog.set_src(store, 1, value);
        prog.insert_after(insn, store);
        return;
    }
    let split = prog.new_insn(Op::Split, ty);
    prog.set_src(split, 0, value);
    let words: [_; 3] = std::array::from_fn(|d| {
        let word = prog.new_lvalue(DataFile::Gpr);
        prog.set_def(split, d, word);
        word
    });
    for (d, word) in words.into_iter().enumerate().rev() {
        let place = word_of_slot(prog, slot, d as i32);
        let store = prog.new_insn(Op::Store, DataType::U32);
        prog.set_src(store, 0, place);
        prog.set_src(store, 1, word);
        prog.insert_after(insn, store);
    }
    prog.insert_after(insn, split);
}

/// Loads a value into a new register in front of an instruction.
fn unspill(prog: &mut Program, insn: InsnId, value: ValueId, slot: ValueId) -> ValueId {
    let ty = DataType::of_size(prog[value].reg.size.into());
    let slot = part_of_slot(prog, slot, value);
    let copy = prog.clone_value(value);
    let in_memory = prog[slot].in_file(DataFile::MemoryLocal);
    if in_memory {
        prog[copy].no_spill = true;
    }
    if in_memory && ty == DataType::B96 {
        let merge = prog.new_insn(Op::Merge, ty);
        for d in 0..3 {
            let place = word_of_slot(prog, slot, d);
            let load = prog.new_insn(Op::Load, DataType::U32);
            let word = prog.new_lvalue(DataFile::Gpr);
            prog.set_def(load, 0, word);
            prog.set_src(load, 0, place);
            prog.insert_before(insn, load);
            prog.set_src(merge, d as usize, word);
            prog[word].no_spill = true;
        }
        prog.set_def(merge, 0, copy);
        prog.insert_before(insn, merge);
        return copy;
    }
    let load = prog.new_insn(if in_memory { Op::Load } else { Op::Cvt }, ty);
    prog.set_def(load, 0, copy);
    prog.set_src(load, 0, slot);
    if prog[copy].in_file(DataFile::Flags) {
        prog[load].flags_def = 0;
    }
    prog.insert_before(insn, load);
    copy
}
