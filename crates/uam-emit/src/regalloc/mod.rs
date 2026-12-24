// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::fmt;

use uam_nv50::{BlockId, InsnId, Op, Program, ValueId};

mod color;
mod constraints;
mod phi;
mod registers;
mod spill;

use registers::Registers;

/// There are not enough registers, also with values in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegAllocError;

impl fmt::Display for RegAllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not enough registers")
    }
}

impl std::error::Error for RegAllocError {}

/// Gives each value a register.
///
/// The program has to be in SSA form, and [`Program::parse_driver_info`] must have set the number
/// of threads. Afterwards values that do not fit are in memory, and the phi functions and other
/// pseudo instructions do nothing, as their operands are in the right registers.
#[doc(alias = "registerAllocation")]
#[doc(alias = "RegAlloc")]
pub fn allocate_registers(prog: &mut Program) -> Result<(), RegAllocError> {
    prog.func.tls_base = prog.tls_size;
    constraints::insert(prog);
    phi::insert_moves(prog);
    let clobbers = written_before_exit(prog);
    prog.func.clobbers.extend(clobbers);

    let mut regs = Registers::new(prog);
    let mut stack_size = 0;
    let mut done = false;
    for _ in 0..3 {
        build_live_sets(prog);
        let insns = prog.order_instructions();
        for bb in prog.func.cfg.dfs(true) {
            build_intervals(prog, bb);
        }
        done = color::color(prog, &insns, &mut regs, &mut stack_size);
        if done {
            break;
        }
    }
    prog.func.tls_size = stack_size;
    if !done {
        return Err(RegAllocError);
    }
    prog.tls_size = prog.tls_size.wrapping_add(stack_size);
    Ok(())
}

/// The registers that are written on any way to the exit.
#[doc(alias = "buildDefSets")]
fn written_before_exit(prog: &mut Program) -> Vec<ValueId> {
    let reachable = prog.func.cfg.dfs(true);
    let Some(exit) = prog.func.cfg_exit.filter(|exit| reachable.contains(exit)) else {
        return Vec::new();
    };
    let sequence = prog.func.cfg.next_sequence();
    let mut values = Vec::new();
    let mut stack = vec![exit];
    while let Some(bb) = stack.pop() {
        let mut next = prog[bb].entry();
        while let Some(insn) = next {
            values.extend(prog[insn].def_values());
            next = prog[insn].next();
        }
        let origins: Vec<_> = prog.func.cfg.incident(bb).map(|edge| edge.0).collect();
        for origin in origins {
            if prog.func.cfg.visit(origin, sequence) {
                stack.push(origin);
            }
        }
    }
    values.sort();
    values.dedup();
    values
}

fn phis(prog: &Program, bb: BlockId) -> Vec<InsnId> {
    prog.block_insns(bb)
        .take_while(|&insn| prog[insn].op == Op::Phi)
        .collect()
}

/// Finds the values that are live at the start of each block.
fn build_live_sets(prog: &mut Program) {
    let Some(root) = prog.func.cfg.root() else {
        return;
    };
    for _ in 0..=prog.func.loop_nesting_bound {
        let sequence = prog.func.cfg.next_sequence();
        // Each entry has the successors that are still to be looked at, the next one at the end.
        let mut stack = vec![open_live_set(prog, root)];
        while let Some((bb, successors, merged)) = stack.last_mut() {
            let bb = *bb;
            let Some(&successor) = successors.last() else {
                let any = *merged;
                stack.pop();
                close_live_set(prog, bb, any);
                continue;
            };
            if prog.func.cfg.visit(successor, sequence) {
                stack.push(open_live_set(prog, successor));
                continue;
            }
            successors.pop();
            let keep = std::mem::replace(merged, true) || prog[bb].live_set.marker;
            let live = std::mem::take(&mut prog[successor].live_set);
            if keep {
                prog[bb].live_set.union_with(&live);
            } else {
                prog[bb].live_set.copy_from(&live);
            }
            prog[successor].live_set = live;
        }
    }
    for bb in prog.blocks() {
        prog[bb].live_set.marker = false;
    }
}

fn open_live_set(prog: &mut Program, bb: BlockId) -> (BlockId, Vec<BlockId>, bool) {
    let size = prog.lvalues().len() as u32;
    prog[bb].live_set.allocate(size, false);
    let successors = prog.func.cfg.outgoing(bb).rev().map(|edge| edge.0);
    (bb, successors.filter(|&other| other != bb).collect(), false)
}

fn close_live_set(prog: &mut Program, bb: BlockId, any: bool) {
    let mut live = std::mem::take(&mut prog[bb].live_set);
    if !any && !live.marker {
        live.fill(0);
    }
    live.marker = true;
    let mut next = prog[bb].entry().and(prog[bb].exit());
    while let Some(id) = next {
        let insn = &prog[id];
        if insn.op == Op::Phi {
            break;
        }
        for def in insn.def_values() {
            live.clear(def.number());
        }
        for src in insn.src_values().filter(|&src| prog[src].is_lvalue()) {
            live.set(src.number());
        }
        next = insn.prev();
    }
    for phi in phis(prog, bb) {
        if let Some(def) = prog[phi].def(0) {
            live.clear(def.number());
        }
    }
    prog[bb].live_set = live;
}

/// Replaces the live set of a block by that at its end.
fn collect_live_values(prog: &mut Program, bb: BlockId) {
    let successors: Vec<_> = prog.func.cfg.outgoing(bb).map(|edge| edge.0).collect();
    let Some((&first, others)) = successors.split_first() else {
        if prog.func.cfg.incident_count(bb) != 0 {
            prog[bb].live_set.fill(0);
        }
        return;
    };
    let mut live = prog[first].live_set.clone();
    for (n, &other) in others.iter().enumerate() {
        // The original overwrites the set with the union of the first two.
        if other != bb || n == 0 {
            live.union_with(&prog[other].live_set);
        }
    }
    live.marker = prog[bb].live_set.marker;
    prog[bb].live_set = live;
}

/// Finds out where in a block the values are live. The instructions have to be in order.
#[doc(alias = "BuildIntervalsPass")]
fn build_intervals(prog: &mut Program, bb: BlockId) {
    collect_live_values(prog, bb);
    let mut live = std::mem::take(&mut prog[bb].live_set);

    // Operands of phi functions are only live at the end of the block that they come from.
    for (successor, _) in prog.func.cfg.outgoing(bb) {
        for phi in phis(prog, successor) {
            if let Some(def) = prog[phi].def(0) {
                live.clear(def.number());
            }
            for src in prog[phi].src_values() {
                let origin = prog.unique_insn(src).and_then(|insn| prog[insn].bb());
                if origin == Some(bb) {
                    live.set(src.number());
                } else {
                    live.clear(src.number());
                }
            }
        }
    }

    if let Some(exit) = prog[bb].exit() {
        let end = prog[exit].serial + 1;
        for value in prog.lvalues() {
            if live.test(value.number()) {
                add_live_range(prog, value, bb, end);
            }
        }
    }

    let mut next = prog[bb].exit();
    while let Some(insn) = next.filter(|&insn| prog[insn].op != Op::Phi) {
        let serial = prog[insn].serial;
        let defs: Vec<_> = prog[insn].def_values().collect();
        for def in defs {
            live.clear(def.number());
            if prog[def].reg.id() >= 0 {
                prog[def].live.extend(serial, serial);
            }
        }
        let srcs: Vec<_> = prog[insn].src_values().collect();
        for src in srcs {
            if prog[src].is_lvalue() && !live.test(src.number()) {
                live.set(src.number());
                add_live_range(prog, src, bb, serial);
            }
        }
        next = prog[insn].prev();
    }
    prog[bb].live_set = live;
}

fn add_live_range(prog: &mut Program, value: ValueId, bb: BlockId, end: i32) {
    let serial = |insn: Option<InsnId>| insn.map_or(0, |insn| prog[insn].serial);
    let insn = prog.unique_insn(value).or(prog[bb].first());
    let mut begin = serial(insn);
    let entry = serial(prog[bb].entry());
    if begin < entry || begin > serial(prog[bb].exit()) {
        begin = entry;
    }
    if begin != end {
        prog[value].live.extend(begin, end);
    }
}
