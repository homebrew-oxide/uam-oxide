// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Removes what nothing uses.

use uam_nv50::{CacheMode, DataFile, DataType, InsnId, Op, Program, ValueId, sub_op};

use super::def_uses;

#[doc(alias = "DeadCodeElim")]
#[doc(alias = "buryAll")]
pub(super) fn eliminate(prog: &mut Program) {
    let mut changed = true;
    while changed {
        changed = false;
        for bb in prog.func.cfg.dfs(true) {
            let mut next = prog[bb].exit();
            while let Some(insn) = next {
                next = prog[insn].prev();
                if prog.is_dead(insn) {
                    changed = true;
                    prog.delete_insn(insn);
                } else {
                    drop_results(prog, insn);
                }
            }
        }
    }
}

/// Removes the results that nothing uses from an instruction that has to stay.
fn drop_results(prog: &mut Program, insn: InsnId) {
    let op = prog[insn].op;
    let sub_op = prog[insn].sub_op;
    let is_load = matches!(op, Op::Vfetch | Op::Load);
    if is_load && sub_op == 0 && prog[insn].def(1).is_some() {
        split_load(prog, insn);
        return;
    }
    if prog[insn].def(0).is_none() || def_uses(prog, insn, 0) != 0 {
        return;
    }
    match op {
        Op::Atom | Op::Suredp | Op::Suredb => {
            prog.set_def(insn, 0, None);
            if op == Op::Atom && sub_op == sub_op::ATOM_EXCH {
                let store = &mut prog[insn];
                store.cache = CacheMode::Cv;
                store.op = Op::Store;
                store.sub_op = 0;
            }
        }
        Op::Load if sub_op == sub_op::LOAD_LOCKED => {
            let locked = prog[insn].def(1);
            prog.set_def(insn, 0, locked);
            prog.set_def(insn, 1, None);
        }
        _ => {}
    }
}

/// Loads only the parts that something uses, with a second instruction if there is a gap.
#[doc(alias = "checkSplitLoad")]
fn split_load(prog: &mut Program, load: InsnId) {
    let parts: Vec<_> = prog[load].def_values().collect();
    let size = |prog: &Program, value: ValueId| i32::from(prog[value].reg.size);
    let is_used =
        |prog: &Program, value: ValueId| prog[value].ref_count() != 0 || prog[value].reg.id() >= 0;
    let used: Vec<_> = parts.iter().map(|&part| is_used(prog, part)).collect();
    let Some(symbol) = prog[load].src(0).filter(|_| used.contains(&false)) else {
        return;
    };
    let mut address = prog[symbol].reg.offset();
    let file = prog[symbol].reg.file;
    let mut first = Vec::new();
    let mut first_size = 0;
    let mut d = 0;
    while d < parts.len() {
        if used[d] {
            if first_size != 0 && address & 0x7 != 0 {
                break;
            }
            first.push(parts[d]);
            first_size += size(prog, parts[d]);
        } else if first.is_empty() {
            address += size(prog, parts[d]);
        } else {
            break;
        }
        d += 1;
    }
    while !file.is_access_supported(DataType::of_size(first_size as u32)) {
        let Some(part) = first.pop() else {
            break;
        };
        first_size -= size(prog, part);
        d -= 1;
    }
    let mut second_address = address + first_size;
    let mut second = Vec::new();
    let mut second_size = 0;
    for d in d..parts.len() {
        if used[d] {
            second.push(parts[d]);
            second_size += size(prog, parts[d]);
        } else if second.is_empty() {
            second_address += size(prog, parts[d]);
        } else {
            break;
        }
    }
    set_load(prog, load, address, first_size, &first);
    if !second.is_empty() {
        let other = prog.clone_insn(load);
        if file == DataFile::MemoryGlobal {
            // A copy does not know its address register. The original crashes later because of
            // that. For other memory it goes on and loads from the wrong address.
            let address = prog[load].indirect(0, 0);
            prog[other].src_mut(0).indirect = prog[load].src_ref(0).indirect;
            prog.set_indirect(other, 0, 0, address);
        }
        set_load(prog, other, second_address, second_size, &second);
        prog.insert_after(load, other);
    }
}

fn set_load(prog: &mut Program, load: InsnId, address: i32, size: i32, parts: &[ValueId]) {
    set_address(prog, load, address);
    let ty = DataType::of_size(size as u32);
    prog[load].set_type(ty, ty);
    for d in 0..4 {
        prog.set_def(load, d, parts.get(d).copied());
    }
}

/// Changes the offset of a load or store, but not that of others with the same symbol.
#[doc(alias = "updateLdStOffset")]
pub(super) fn set_address(prog: &mut Program, insn: InsnId, offset: i32) {
    let Some(mut symbol) = prog[insn].src(0) else {
        return;
    };
    if prog[symbol].reg.offset() == offset {
        return;
    }
    if prog[symbol].ref_count() > 1 {
        symbol = prog.clone_value(symbol);
        prog.set_src(insn, 0, symbol);
    }
    prog[symbol].reg.set_offset(offset);
}
