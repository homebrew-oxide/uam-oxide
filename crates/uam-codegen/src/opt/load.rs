// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Operands that take constants, memory and offsets directly.

use std::ops::ControlFlow;

use uam_nv50::{Builder, DataFile, DataType, InsnId, Modifier, Op, Program, sub_op};

use super::{for_each_insn, origin};
use crate::build::Build;

/// Reads constants and constant buffers directly instead of loading them into registers first.
#[doc(alias = "LoadPropagation")]
pub(super) fn propagate(prog: &mut Program) {
    for_each_insn(prog, |prog, insn| {
        if matches!(prog[insn].op, Op::Call | Op::Pfetch) {
            return;
        }
        if prog[insn].src(1).is_some() {
            order_sources(prog, insn);
        }
        let mut s = 0;
        while prog[insn].src(s).is_some() {
            replace_load(prog, insn, s);
            s += 1;
        }
    });
}

fn replace_load(prog: &mut Program, insn: InsnId, s: usize) {
    let Some(load) = origin(prog, insn, s) else {
        return;
    };
    if prog[load].fixed
        || !matches!(prog[load].op, Op::Load | Op::Mov)
        || !prog.insn_can_load(insn, s, load)
    {
        return;
    }
    let (value, address) = (prog[load].src(0), prog[load].indirect(0, 0));
    prog.set_src(insn, s, value);
    if address.is_some() {
        prog.set_indirect(insn, s, 0, address);
    }
    if super::def_uses(prog, load, 0) == 0 {
        prog.delete_insn(load);
    }
}

/// Whether an instruction loads from a constant buffer or a constant other than 0.
fn loads_constant(prog: &Program, load: InsnId) -> bool {
    match prog[load].op {
        Op::Load => prog.src_file(load, 0) == DataFile::MemoryConst,
        Op::Mov => {
            matches!(prog[load].d_type.size(), 4 | 8)
                && prog
                    .src_immediate(load, 0)
                    .is_some_and(|imm| !imm.is_integer(0))
        }
        _ => false,
    }
}

#[doc(alias = "isAttribOrSharedLoad")]
fn loads_attribute(prog: &Program, load: InsnId) -> bool {
    match prog[load].op {
        Op::Vfetch => true,
        Op::Load => matches!(
            prog.src_file(load, 0),
            DataFile::ShaderInput | DataFile::MemoryShared
        ),
        _ => false,
    }
}

/// Swaps the first two operands when only the second one can take what the first one loads.
#[doc(alias = "checkSwapSrc01")]
fn order_sources(prog: &mut Program, insn: InsnId) {
    let (op, sub) = (prog[insn].op, prog[insn].sub_op);
    let can_swap = match op {
        Op::Set | Op::Slct | Op::Sub => true,
        Op::Xmad => {
            sub & sub_op::XMAD_CMODE_MASK != sub_op::XMAD_CBCC && sub & sub_op::XMAD_MRG == 0
        }
        _ => op.is_commutative(),
    };
    if !can_swap || prog.src_file(insn, 1) != DataFile::Gpr || op == Op::Set && sub != 0 {
        return;
    }
    let origins = [0, 1].map(|s| origin(prog, insn, s));
    let refs = [0, 1].map(|s| prog[insn].src(s).map_or(0, |src| prog[src].ref_count()));
    let loadable = |load: Option<InsnId>| {
        load.is_some_and(|load| loads_constant(prog, load) && prog.insn_can_load(insn, 1, load))
    };
    let is_attribute = |load: Option<InsnId>| load.is_some_and(|load| loads_attribute(prog, load));
    let swap = if loadable(origins[0]) {
        !loadable(origins[1]) || refs[0] < refs[1]
    } else {
        is_attribute(origins[1]) && !is_attribute(origins[0])
    };
    if !swap {
        return;
    }
    prog.swap_sources(insn, 0, 1);
    let changed = &mut prog[insn];
    match op {
        Op::Set | Op::SetAnd | Op::SetOr | Op::SetXor => {
            let cc = changed.cmp().expect("the instruction compares").reverse();
            changed.set_cmp(cc);
        }
        Op::Slct => {
            let cc = changed.cmp().expect("the instruction compares").inverse();
            changed.set_cmp(cc);
        }
        Op::Sub => {
            for s in 0..2 {
                let src = changed.src_mut(s);
                src.mods = src.mods ^ Modifier::NEG;
            }
        }
        Op::Xmad => {
            let high = sub >> 1 & sub_op::xmad_h1(0) | sub << 1 & sub_op::xmad_h1(1);
            changed.sub_op = sub & !sub_op::XMAD_H1_MASK | high;
        }
        _ => {}
    }
}

struct Indirect<'p> {
    prog: &'p mut Program,
    bld: Builder,
}

impl Build for Indirect<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

/// Moves constants from the register of an address into the offset.
#[doc(alias = "IndirectPropagation")]
pub(super) fn propagate_indirect(prog: &mut Program) {
    let mut pass = Indirect {
        prog,
        bld: Builder::default(),
    };
    pass.visit_insns(|pass, insn| {
        let mut s = 0;
        while pass.prog[insn].src(s).is_some() {
            pass.fold_address(insn, s);
            s += 1;
        }
        ControlFlow::Continue(())
    });
}

impl Indirect<'_> {
    fn fold_address(&mut self, insn: InsnId, s: usize) {
        let prog = &mut *self.prog;
        let address = prog[insn].indirect(s, 0);
        let Some(sum) = address.and_then(|address| prog[address].insn()) else {
            return;
        };
        let op = prog[sum].op;
        let constant = match op {
            Op::Add | Op::Sub => {
                if prog[sum].d_type.is_float() || prog.src_file(sum, 0) != DataFile::Gpr {
                    return;
                }
                1
            }
            Op::Mov => 0,
            Op::Shladd => 2,
            _ => return,
        };
        let Some(offset) = prog.src_immediate(sum, constant) else {
            return;
        };
        let offset = if op == Op::Sub {
            offset.s32().wrapping_neg()
        } else {
            offset.s32()
        };
        if !prog.insn_can_load_offset(insn, s, offset) {
            return;
        }
        let rest = match op {
            Op::Mov => None,
            Op::Shladd => {
                let (value, amount) = (prog[sum].src(0), prog[sum].src(1));
                self.bld.set_position(self.prog, insn, false);
                Some(self.ssa_op2(Op::Shl, DataType::U32, value, amount))
            }
            _ => prog[sum].src(0),
        };
        let prog = &mut *self.prog;
        prog.set_indirect(insn, s, 0, rest);
        if let Some(symbol) = prog[insn].src(s) {
            let symbol = prog.clone_value(symbol);
            prog.set_src(insn, s, symbol);
            let reg = &mut prog[symbol].reg;
            reg.set_offset(reg.offset().wrapping_add(offset));
        }
    }
}
