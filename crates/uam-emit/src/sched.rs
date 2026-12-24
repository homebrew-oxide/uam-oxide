// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

//! The control words: they tell the hardware how long to wait before each instruction.
//!
//! The control of one instruction has 21 bits: 4 for the cycles until the next instruction, 1 that
//! lets it start in the same cycle, 3 each for the barrier that is released when the results are
//! written and the one for when the operands are read (7 for none), 6 for the barriers to wait
//! for, and 4 for the operands that the next instruction uses again.

use uam_nv50::{BitSet, BlockId, DataFile, EdgeKind, InsnId, Op, OpClass, Program, ValueId};

use crate::latency::{can_reuse_operands, latency, needs_barrier};

const NO_BARRIERS: u32 = 0x7e0;
const BARRIERS: u32 = 6;
const MIN_DELAY: i32 = 0x1;
const MAX_DELAY: i32 = 0xf;
/// The register that is always 0.
const ZERO: i32 = 255;

/// Sets the control of all instructions. The function has to know the order of its blocks.
#[doc(alias = "SchedDataCalculatorGM107")]
pub fn schedule(prog: &mut Program) {
    prog.order_instructions();
    let mut scheduler = Scheduler {
        ready: vec![Ready::default(); prog.blocks().len()],
        last_dual_issued: false,
    };
    for at in 0..prog.func.order.len() {
        scheduler.schedule_block(prog, at);
    }
}

/// The cycles in which registers are ready, counted from the start of the block and, behind it,
/// from its end. The predicates and the flags are behind the 256 registers, as in the original,
/// where a wide value at the zero register runs into them.
#[doc(alias = "RegScores")]
#[derive(Clone)]
struct Ready([i32; Self::FLAGS + 1]);

impl Default for Ready {
    fn default() -> Self {
        Self([0; Self::FLAGS + 1])
    }
}

impl Ready {
    const PREDICATES: usize = 256;
    const FLAGS: usize = Self::PREDICATES + 8;

    /// The places of a value, none for memory and immediates.
    fn places(&mut self, prog: &Program, value: ValueId) -> &mut [i32] {
        let reg = &prog[value].reg;
        let id = reg.id() as usize;
        let range = match reg.file {
            DataFile::Gpr => id..id.saturating_add(usize::from(reg.size) / 4),
            DataFile::Predicate => {
                Self::PREDICATES.saturating_add(id)..(Self::PREDICATES + 1).saturating_add(id)
            }
            DataFile::Flags => Self::FLAGS..Self::FLAGS + 1,
            _ => 0..0,
        };
        self.0.get_mut(range).unwrap_or_default()
    }

    /// How long an instruction has to wait for its operands.
    #[doc(alias = "calcDelay")]
    fn delay(&mut self, prog: &Program, insn: InsnId, cycle: i32) -> i32 {
        prog[insn]
            .src_values()
            .flat_map(|src| self.places(prog, src).iter().copied().max())
            .map(|ready| ready - cycle)
            .fold(0, i32::max)
    }

    #[doc(alias = "commitInsn")]
    fn write_results(&mut self, prog: &Program, insn: InsnId, cycle: i32) {
        let ready = cycle + latency(prog, insn);
        for def in prog[insn].def_values() {
            let ready = if prog[def].in_file(DataFile::Predicate) {
                cycle + 13
            } else {
                ready
            };
            self.places(prog, def).fill(ready);
        }
    }

    #[doc(alias = "getLatest")]
    fn latest(&self) -> i32 {
        self.0.iter().copied().fold(0, i32::max)
    }
}

struct Scheduler {
    ready: Vec<Ready>,
    last_dual_issued: bool,
}

impl Scheduler {
    fn schedule_block(&mut self, prog: &mut Program, at: usize) {
        let bb = prog.func.order[at];
        let mut next = prog[bb].entry();
        while let Some(insn) = next {
            prog[insn].sched = NO_BARRIERS;
            next = prog[insn].next();
        }
        insert_barriers(prog, bb);

        let index = bb.0 as usize;
        let mut ready = std::mem::take(&mut self.ready[index]);
        for (origin, kind) in prog.func.cfg.incident(bb) {
            if kind != EdgeKind::Back {
                let behind = &self.ready[origin.0 as usize];
                for (ours, theirs) in ready.0.iter_mut().zip(&behind.0) {
                    *ours = (*ours).max(*theirs);
                }
            }
        }

        if let Some(start) = prog[bb].entry()
            && prog.func.cfg.incident_count(bb) > 0
        {
            for barrier in 0..BARRIERS {
                wait_for(prog, start, barrier);
            }
        }
        let mut cycle = 0;
        let mut current = prog[bb].entry();
        while let Some(insn) = current {
            ready.write_results(prog, insn, cycle);
            current = prog[insn].next();
            if let Some(next) = current {
                let delay = ready.delay(prog, next, cycle);
                self.set_delay(prog, insn, delay, Some(next));
                cycle += stall(prog, insn);
                set_reuse(prog, insn, next);
                continue;
            }
            let delay = delay_behind_block(prog, bb, insn, &mut ready, cycle);
            let next = prog.func.order.get(at + 1);
            let next = next.and_then(|&next| prog[next].entry());
            self.set_delay(prog, insn, delay, next);
            cycle += stall(prog, insn);
        }
        for place in &mut ready.0 {
            *place -= cycle;
        }
        self.ready[index] = ready;
    }

    /// Sets how many cycles the next instruction has to wait.
    fn set_delay(
        &mut self,
        prog: &mut Program,
        insn: InsnId,
        mut delay: i32,
        next: Option<InsnId>,
    ) {
        let op = prog[insn].op;
        if matches!(op, Op::Exit | Op::Bar | Op::Membar) {
            delay = MAX_DELAY;
        } else if matches!(op, Op::Quadon | Op::Quadpop)
            || op.class() == OpClass::Flow
            || prog[insn].join
        {
            delay = 0xd;
        }

        let (write, read) = (write_barrier(prog, insn), read_barrier(prog, insn));
        if delay <= MIN_DELAY && write & read != 7 {
            // A barrier needs two cycles until it can be waited for.
            let waits = |next| waited_barriers(prog, next) & (1 << write | 1 << read) != 0;
            if next.is_none_or(waits) {
                delay = 2;
            }
        }

        self.last_dual_issued = !self.last_dual_issued
            && delay <= 1
            && next.is_some_and(|next| prog.can_dual_issue(insn, next));
        prog[insn].sched |= if self.last_dual_issued {
            1 << 4
        } else {
            delay.clamp(MIN_DELAY, MAX_DELAY) as u32
        };
    }
}

/// How long the last instruction of a block has to wait for the blocks behind it.
fn delay_behind_block(
    prog: &Program,
    bb: BlockId,
    last: InsnId,
    ready: &mut Ready,
    cycle: i32,
) -> i32 {
    let mut delay = -1;
    for (successor, kind) in prog.func.cfg.outgoing(bb) {
        if kind != EdgeKind::Back {
            delay = delay.max(match prog[successor].entry() {
                Some(next) => ready.delay(prog, next, cycle),
                None => latency(prog, last),
            });
            continue;
        }
        // Not only the first instruction of the loop may read something that is not ready.
        let latest = ready.latest();
        let mut at = cycle;
        for next in prog.block_insns(successor) {
            if at >= latest {
                break;
            }
            delay = delay.max(ready.delay(prog, next, at));
            at += stall(prog, next);
        }
    }
    delay
}

fn stall(prog: &Program, insn: InsnId) -> i32 {
    (prog[insn].sched & 0xf) as i32
}

#[doc(alias = "getWrDepBar")]
fn write_barrier(prog: &Program, insn: InsnId) -> u32 {
    prog[insn].sched >> 5 & 7
}

#[doc(alias = "getRdDepBar")]
fn read_barrier(prog: &Program, insn: InsnId) -> u32 {
    prog[insn].sched >> 8 & 7
}

/// A bit for each barrier that the instruction waits for.
#[doc(alias = "getWtDepBar")]
fn waited_barriers(prog: &Program, insn: InsnId) -> u32 {
    prog[insn].sched >> 11 & 0x3f
}

#[doc(alias = "emitWtDepBar")]
fn wait_for(prog: &mut Program, insn: InsnId, barrier: u32) {
    prog[insn].sched |= 1 << (11 + barrier);
}

/// Marks the operands that the next instruction has at the same place.
#[doc(alias = "setReuseFlag")]
fn set_reuse(prog: &mut Program, insn: InsnId, next: InsnId) {
    let current = &prog[insn];
    if !can_reuse_operands(current.op) || current.s_type.size() != 4 {
        return;
    }
    let id = |value: ValueId| prog[prog[value].join].reg.id();
    let is_gpr = |value: &ValueId| prog[*value].in_file(DataFile::Gpr);
    let writes_words = current.d_type.size() == 4;
    let is_changed = |reg| {
        let mut defs = current.def_values().filter(is_gpr);
        writes_words && defs.any(|def| id(def) == reg)
    };
    let mut reused = 0;
    for (s, src) in current.src_values().enumerate() {
        let reg = id(src);
        let same = prog[next].src(s).filter(is_gpr);
        if is_gpr(&src)
            && reg != ZERO
            && !is_changed(reg)
            && same.is_some_and(|same| prog[same].reg.id() == reg)
        {
            reused |= 1 << (17 + s);
        }
    }
    prog[insn].sched |= reused;
}

/// Lets instructions wait for others that take a number of cycles that is not known.
#[doc(alias = "insertBarriers")]
fn insert_barriers(prog: &mut Program, bb: BlockId) {
    // The barriers that are in use and the instructions that wait for them.
    let mut live: Vec<(u32, i32)> = Vec::new();
    let mut taken = BitSet::new(BARRIERS);
    let mut current = prog[bb].entry();
    while let Some(insn) = current {
        current = prog[insn].next();
        let serial = prog[insn].serial;
        live.retain(|&(barrier, end)| {
            if serial >= end {
                wait_for(prog, insn, barrier);
                taken.clear(barrier);
            }
            serial < end
        });

        let mut take_barrier = || {
            let barrier = taken.find_free_range(1, BARRIERS).unwrap_or(5);
            taken.set(barrier);
            barrier
        };
        let mut first_use = None;
        if needs_write_barrier(prog, insn) {
            first_use = find_first_use(prog, insn);
            let barrier = take_barrier();
            prog[insn].sched = prog[insn].sched & !0xe0 | barrier << 5;
            live.extend(first_use.map(|end| (barrier, end)));
        }
        if needs_read_barrier(prog, insn) {
            let first_def = find_first_def(prog, insn);
            if let (Some(first_use), Some(first_def)) = (first_use, first_def)
                && first_use <= first_def
            {
                continue;
            }
            let barrier = take_barrier();
            prog[insn].sched = prog[insn].sched & !0x700 | barrier << 8;
            live.extend(first_def.map(|end| (barrier, end)));
        }
    }
    remove_useless_waits(prog, bb);
}

/// Removes waits for barriers that something else already waited for.
fn remove_useless_waits(prog: &mut Program, bb: BlockId) {
    let mut alive = 0;
    let mut current = prog[bb].entry();
    while let Some(insn) = current {
        let waited = waited_barriers(prog, insn);
        prog[insn].sched &= !((waited & !alive) << 11);
        alive &= !waited;
        for barrier in [write_barrier(prog, insn), read_barrier(prog, insn)] {
            if barrier < BARRIERS {
                alive |= 1 << barrier;
            }
        }
        current = prog[insn].next();
    }
}

/// Whether others have to wait until the instruction has read its operands.
#[doc(alias = "needRdDepBar")]
fn needs_read_barrier(prog: &Program, insn: InsnId) -> bool {
    if !needs_barrier(prog, insn) {
        return false;
    }
    let registers = |value: ValueId| {
        let reg = prog[prog[value].join].reg;
        let is_real = prog[value].in_file(DataFile::Gpr) && reg.id() != ZERO;
        let words = if is_real { i32::from(reg.size) / 4 } else { 0 };
        reg.id()..reg.id().saturating_add(words)
    };
    let defs: Vec<_> = prog[insn].def_values().map(registers).collect();
    let mut srcs = prog[insn].src_values().flat_map(registers);
    srcs.any(|reg| !defs.iter().any(|def| def.contains(&reg)))
}

/// Whether others have to wait for the results of the instruction.
#[doc(alias = "needWrDepBar")]
fn needs_write_barrier(prog: &Program, insn: InsnId) -> bool {
    needs_barrier(prog, insn)
        && prog[insn].def_values().any(|def| {
            matches!(
                prog[def].reg.file,
                DataFile::Gpr | DataFile::Flags | DataFile::Predicate
            )
        })
}

#[doc(alias = "doesInsnWriteTo")]
fn writes(prog: &Program, insn: InsnId, value: ValueId) -> bool {
    let reg = &prog[value].reg;
    prog[insn].def_values().any(|def| {
        let def = &prog[def].reg;
        let words = |size: u8| i32::from(size) / 4;
        def.file == reg.file
            && match reg.file {
                DataFile::Gpr => {
                    reg.id().wrapping_add(words(reg.size)) > def.id()
                        && reg.id() < def.id().wrapping_add(words(def.size))
                }
                DataFile::Predicate | DataFile::Flags => reg.id() == def.id(),
                _ => false,
            }
    })
}

/// The first instruction of the block that reads or writes a result.
fn find_first_use(prog: &Program, insn: InsnId) -> Option<i32> {
    let mut behind = std::iter::successors(prog[insn].next(), |&next| prog[next].next());
    let found = behind.find(|&next| {
        let mut values = prog[next].src_values().chain(prog[next].def_values());
        values.any(|value| writes(prog, insn, value))
    });
    found.map(|found| prog[found].serial)
}

/// The first instruction of the block that writes to an operand.
fn find_first_def(prog: &Program, insn: InsnId) -> Option<i32> {
    let mut behind = std::iter::successors(prog[insn].next(), |&next| prog[next].next());
    let found = behind.find(|&next| {
        let mut srcs = prog[insn].src_values();
        srcs.any(|src| writes(prog, next, src))
    });
    found.map(|found| prog[found].serial)
}
