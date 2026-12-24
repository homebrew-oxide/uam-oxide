// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Simpler forms of single instructions.

use std::ops::ControlFlow;

use uam_nv50::{
    Builder, DataFile, DataType, InsnId, Modifier, Op, Program, RoundMode, SysVal, ValueId,
};

use super::{def_uses, for_each_insn, origin, unique_origin};
use crate::build::Build;

const F32: DataType = DataType::F32;
const S32: DataType = DataType::S32;
const U32: DataType = DataType::U32;

struct Algebra<'p> {
    prog: &'p mut Program,
    bld: Builder,
}

impl Build for Algebra<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

/// Combines pairs of instructions and removes those that do nothing.
#[doc(alias = "AlgebraicOpt")]
pub(super) fn simplify(prog: &mut Program) {
    let mut pass = Algebra {
        prog,
        bld: Builder::default(),
    };
    pass.visit_insns(|pass, insn| {
        match pass.prog[insn].op {
            Op::Add => add(pass.prog, insn),
            Op::Rcp => rcp(pass.prog, insn),
            Op::Min | Op::Max => min_max(pass.prog, insn),
            Op::Slct => select(pass.prog, insn),
            Op::And | Op::Or | Op::Xor => logic(pass.prog, insn),
            Op::Cvt => {
                if !comparison_to_integer(pass.prog, insn) {
                    rounding(pass.prog, insn);
                    part_of_register(pass.prog, insn);
                }
            }
            Op::Neg => negated_flag(pass.prog, insn),
            Op::Extbf => pass.thread_id(insn),
            _ => {}
        }
        ControlFlow::Continue(())
    });
}

fn is_gpr(prog: &Program, insn: InsnId, s: usize) -> bool {
    prog.src_file(insn, s) == DataFile::Gpr
}

/// Combines an addition with a multiplication.
#[doc(alias = "handleADD")]
#[doc(alias = "tryADDToMADOrSAD")]
fn add(prog: &mut Program, add: InsnId) {
    if !is_gpr(prog, add, 0) || !is_gpr(prog, add, 1) || prog[add].precise {
        return;
    }
    let single_mul = |s: usize| {
        let src = prog[add].src(s).filter(|&src| prog[src].ref_count() == 1)?;
        let mul = prog.unique_insn(src)?;
        (prog[mul].op == Op::Mul).then_some((s, mul))
    };
    let Some((s, mul)) = single_mul(0).or_else(|| single_mul(1)) else {
        return;
    };
    let (sum, product) = (&prog[add], &prog[mul]);
    if product.bb() != sum.bb()
        || product.saturate
        || product.post_factor != 0
        || product.dnz
        || product.precise
        || sum.d_type.size() != product.d_type.size()
        || sum.d_type.is_float() != product.d_type.is_float()
    {
        return;
    }
    let (a, b) = (*product.src_ref(0), *product.src_ref(1));
    let (own, other) = (*sum.src_ref(s), *sum.src_ref(1 - s));
    let mods = a.mods | b.mods | own.mods | other.mods;
    if mods | Modifier::NEG != Modifier::NEG {
        return;
    }
    let (sub_op, d_type, s_type) = (product.sub_op, product.d_type, product.s_type);
    let mad = &mut prog[add];
    mad.op = Op::Mad;
    mad.sub_op = sub_op;
    mad.dnz = false;
    mad.set_type(d_type, s_type);
    prog.set_src_ref(add, 2, other);
    prog.set_src(add, 0, a.value());
    prog[add].src_mut(0).mods = a.mods ^ own.mods;
    prog.set_src(add, 1, b.value());
    prog[add].src_mut(1).mods = b.mods;
}

#[doc(alias = "handleMINMAX")]
fn min_max(prog: &mut Program, insn: InsnId) {
    let (a, b) = (*prog[insn].src_ref(0), *prog[insn].src_ref(1));
    let Some(value) = a.value().filter(|_| a.value() == b.value()) else {
        return;
    };
    if !prog[value].in_file(DataFile::Gpr) || a.mods != b.mods {
        return;
    }
    if prog.may_replace_def(insn, 0, a.mods) {
        prog.replace_def(insn, 0, value, a.mods, false);
        prog.delete_insn(insn);
    } else {
        prog[insn].op = Op::Cvt;
        prog.set_src(insn, 1, None);
    }
}

#[doc(alias = "handleRCP")]
fn rcp(prog: &mut Program, insn: InsnId) {
    let Some(inner) = unique_origin(prog, insn, 0) else {
        return;
    };
    let src = *prog[insn].src_ref(0);
    match prog[inner].op {
        Op::Rcp => {
            let inner = *prog[inner].src_ref(0);
            prog[insn].op = (src.mods * inner.mods).op();
            prog.set_src(insn, 0, inner.value());
        }
        Op::Sqrt => {
            let inner = *prog[inner].src_ref(0);
            prog[insn].op = Op::Rsq;
            prog.set_src(insn, 0, inner.value());
            prog[insn].src_mut(0).mods = src.mods * inner.mods;
        }
        _ => {}
    }
}

#[doc(alias = "handleSLCT")]
fn select(prog: &mut Program, insn: InsnId) {
    let slct = &prog[insn];
    let (a, b) = (slct.src(0), slct.src(1));
    let (Some(cc), Some(number)) = (slct.cmp(), slct.src(2)) else {
        return;
    };
    if prog[number].is_imm() {
        if prog[number].reg.compare(cc, 0.0) {
            prog.set_src(insn, 0, b);
        }
    } else if a != b {
        return;
    }
    prog[insn].op = Op::Mov;
    prog.set_src(insn, 1, None);
    prog.set_src(insn, 2, None);
}

/// Combines two comparisons.
#[doc(alias = "handleLOGOP")]
fn logic(prog: &mut Program, insn: InsnId) {
    if !is_gpr(prog, insn, 0) || !is_gpr(prog, insn, 1) {
        return;
    }
    let op = prog[insn].op;
    let src = *prog[insn].src_ref(0);
    if src.value() == prog[insn].src(1) {
        if op != Op::Xor
            && let Some(value) = src.value()
            && prog.may_replace_def(insn, 0, src.mods)
        {
            prog.replace_def(insn, 0, value, src.mods, false);
            prog.delete_insn(insn);
        }
        return;
    }
    let (Some(mut first), Some(mut second)) = (origin(prog, insn, 0), origin(prog, insn, 1)) else {
        return;
    };
    if prog[first].fixed || prog[second].fixed {
        return;
    }
    if prog[second].op != Op::Set {
        std::mem::swap(&mut first, &mut second);
    }
    let op = match op {
        Op::And => Op::SetAnd,
        Op::Xor => Op::SetXor,
        _ => Op::SetOr,
    };
    let is_set =
        |insn: InsnId| matches!(prog[insn].op, Op::Set | Op::SetAnd | Op::SetOr | Op::SetXor);
    let reads = |a: InsnId, b: InsnId| (0..2).any(|s| prog[a].src(s) == prog[b].def(0));
    if prog[second].op != Op::Set
        || !op.is_supported(prog[second].s_type)
        || !is_set(first)
        || def_uses(prog, first, 0) > 1 && def_uses(prog, second, 0) > 1
        || prog[first].predicate().is_some()
        || prog[second].predicate().is_some()
        || reads(first, second)
        || reads(second, first)
    {
        return;
    }
    let first = prog.clone_insn_forward(first);
    let second = prog.clone_insn(second);
    prog.insert_after(insn, second);
    prog.insert_after(insn, first);
    prog[first].d_type = DataType::U8;
    let predicate = prog[first].def(0);
    if let Some(predicate) = predicate {
        prog[predicate].reg.file = DataFile::Predicate;
        prog[predicate].reg.size = 1;
    }
    prog.set_src(second, 2, predicate);
    prog[second].op = op;
    let result = prog[insn].def(0);
    prog.set_def(second, 0, result);
    prog.delete_insn(insn);
}

/// Lets a comparison return an integer instead of converting its result. Returns whether it did.
#[doc(alias = "handleCVT_NEG")]
fn comparison_to_integer(prog: &mut Program, cvt: InsnId) -> bool {
    let Some(set) = converted_comparison(prog, cvt) else {
        return false;
    };
    let result = prog[cvt].def(0);
    let integer = prog.clone_insn(set);
    prog[integer].d_type = U32;
    prog.set_def(integer, 0, result);
    prog.insert_after(cvt, integer);
    prog.delete_insn(cvt);
    true
}

fn converted_comparison(prog: &Program, cvt: InsnId) -> Option<InsnId> {
    let has_types = |insn: InsnId, d_type, s_type| {
        let insn = &prog[insn];
        (insn.d_type, insn.s_type) == (d_type, s_type)
    };
    let plain_origin =
        |insn| origin(prog, insn, 0).filter(|_| prog[insn].src_ref(0).mods.is_none());
    if !has_types(cvt, S32, F32) {
        return None;
    }
    let neg =
        plain_origin(cvt).filter(|&neg| prog[neg].op == Op::Neg && prog[neg].d_type == F32)?;
    let inner = plain_origin(neg)?;
    if prog[inner].op == Op::Cvt && has_types(inner, F32, S32) {
        let abs = origin(prog, inner, 0);
        let abs = abs.filter(|&abs| prog[abs].op == Op::Abs && prog[abs].s_type == S32)?;
        plain_origin(abs).filter(|&set| prog[set].op == Op::Set && prog[set].d_type == U32)
    } else {
        Some(inner).filter(|&set| prog[set].op == Op::Set && prog[set].d_type == F32)
    }
}

/// Rounds while converting.
#[doc(alias = "handleCVT_CVT")]
fn rounding(prog: &mut Program, cvt: InsnId) {
    let Some(inner) = origin(prog, cvt, 0) else {
        return;
    };
    let (outer, inner) = (&prog[cvt], &prog[inner]);
    if inner.saturate
        || inner.sub_op != 0
        || inner.d_type != inner.s_type
        || inner.d_type != outer.s_type
    {
        return;
    }
    let mut rnd = match inner.op {
        Op::Ceil => RoundMode::Pi,
        Op::Floor => RoundMode::Mi,
        Op::Trunc => RoundMode::Zi,
        Op::Cvt => inner.rnd,
        _ => return,
    };
    if !outer.d_type.is_float() || !inner.s_type.is_float() {
        rnd = match rnd {
            RoundMode::N | RoundMode::Ni => RoundMode::N,
            RoundMode::M | RoundMode::Mi => RoundMode::M,
            RoundMode::Z | RoundMode::Zi => RoundMode::Z,
            RoundMode::P | RoundMode::Pi => RoundMode::P,
        };
    }
    let (src, s_type) = (*inner.src_ref(0), inner.s_type);
    prog[cvt].rnd = rnd;
    prog.set_src(cvt, 0, src.value());
    prog[cvt].src_mut(0).mods *= src.mods;
    prog[cvt].s_type = s_type;
}

/// Converts 8 or 16 bits of a register without extracting them.
#[doc(alias = "handleCVT_EXTBF")]
fn part_of_register(prog: &mut Program, cvt: InsnId) {
    let mut s_type = prog[cvt].s_type;
    let Some(inner) = origin(prog, cvt, 0).filter(|_| matches!(s_type, U32 | S32)) else {
        return;
    };
    let constant = |insn, s| prog.src_immediate(insn, s).map(|imm| imm.u32());
    // The amount of a shift by whole parts.
    let shift = |insn: InsnId, width: u32| constant(insn, 1).filter(|by| by & (width - 1) == 0);
    let (mut arg, width, mut offset) = match prog[inner].op {
        Op::Extbf => {
            let Some(field) = constant(inner, 1) else {
                return;
            };
            let (width, offset) = (field >> 8 & 0xff, field & 0xff);
            if !matches!(width, 8 | 16) || offset & (width - 1) != 0 {
                return;
            }
            (prog[inner].src(0), width, offset)
        }
        Op::And => {
            let masks = [0, 1].map(|s| constant(inner, s));
            let (mask, arg) = match masks {
                [Some(mask), _] => (mask, prog[inner].src(1)),
                [None, Some(mask)] => (mask, prog[inner].src(0)),
                _ => return,
            };
            let width = match mask {
                0xff => 8,
                0xffff => 16,
                _ => return,
            };
            let shifted = arg
                .and_then(|arg| prog[arg].insn())
                .filter(|&shr| prog[shr].op == Op::Shr && prog[shr].s_type == s_type);
            let shifted = shifted.and_then(|shr| Some((prog[shr].src(0), shift(shr, width)?)));
            let (arg, offset) = shifted.unwrap_or((arg, 0));
            s_type = U32;
            (arg, width, offset)
        }
        Op::Shr if prog[inner].s_type == s_type => {
            let (width, offset) = match constant(inner, 1) {
                Some(24) => (8, 24),
                Some(16) => (16, 16),
                _ => return,
            };
            (prog[inner].src(0), width, offset)
        }
        _ => return,
    };
    let shl = arg.and_then(|arg| prog[arg].insn());
    if let Some(shl) = shl.filter(|&shl| prog[shl].op == Op::Shl)
        && let Some(by) = shift(shl, width).filter(|&by| by <= offset)
    {
        arg = prog[shl].src(0);
        offset -= by;
    }
    prog[cvt].s_type = match (width, s_type) {
        (8, U32) => DataType::U8,
        (8, _) => DataType::S8,
        (_, U32) => DataType::U16,
        _ => DataType::S16,
    };
    prog.set_src(cvt, 0, arg);
    prog[cvt].sub_op = (offset >> 3) as u16;
}

/// The result of a comparison is -1 already, so it does not have to be negated.
#[doc(alias = "handleNEG")]
fn negated_flag(prog: &mut Program, neg: InsnId) {
    if prog[neg].s_type.is_float() {
        return;
    }
    let Some(and) = origin(prog, neg, 0).filter(|&and| prog[and].op == Op::And) else {
        return;
    };
    let (flag, one) = match [0, 1].map(|s| prog.src_immediate(and, s)) {
        [Some(one), _] => (1, one),
        [None, Some(one)] => (0, one),
        _ => return,
    };
    let Some(set) = origin(prog, and, flag).filter(|_| one.is_integer(1)) else {
        return;
    };
    if matches!(prog[set].op, Op::Set | Op::SetAnd | Op::SetOr | Op::SetXor)
        && !prog[set].d_type.is_float()
        && let Some(value) = prog[set].def(0)
    {
        prog.replace_def(neg, 0, value, Modifier::NONE, false);
    }
}

impl Algebra<'_> {
    /// Reads one component of the number of the thread instead of all.
    #[doc(alias = "handleEXTBF_RDSV")]
    fn thread_id(&mut self, insn: InsnId) {
        let prog = &*self.prog;
        let Some(read) = unique_origin(prog, insn, 0) else {
            return;
        };
        let is_combined = |symbol: ValueId| prog[symbol].reg.sv().0 == SysVal::CombinedTid;
        if prog[read].op != Op::Rdsv
            || !prog[read].src(0).is_some_and(is_combined)
            || def_uses(prog, read, 0) > 1
        {
            return;
        }
        let field = prog.src_immediate(insn, 1).map(|field| field.u32());
        let index = match field {
            Some(0x1000) => 0,
            Some(0x0a10) => 1,
            Some(0x061a) => 2,
            _ => return,
        };
        let symbol = self.sysval(SysVal::Tid, index);
        self.prog[insn].op = Op::Rdsv;
        self.prog.set_src(insn, 0, symbol);
        self.prog.set_src(insn, 1, None);
    }
}

/// Uses modifiers of operands and results instead of extra instructions.
#[doc(alias = "ModifierFolding")]
pub(super) fn fold_modifiers(prog: &mut Program) {
    for_each_insn(prog, |prog, insn| {
        for s in 0..3 {
            if prog[insn].src(s).is_none() {
                break;
            }
            fold_modifier(prog, insn, s);
        }
        if prog[insn].op != Op::Sat {
            return;
        }
        let Some(inner) = origin(prog, insn, 0) else {
            return;
        };
        if def_uses(prog, inner, 0) <= 1 && prog.is_sat_supported(inner) {
            prog[inner].saturate = true;
            let result = prog[insn].def(0);
            prog.set_def(inner, 0, result);
            prog.delete_insn(insn);
        }
    });
}

fn fold_modifier(prog: &mut Program, insn: InsnId, s: usize) {
    let Some(inner) = origin(prog, insn, s) else {
        return;
    };
    let (outer_op, inner_op) = (prog[insn].op, prog[inner].op);
    if prog[inner].pred_src >= 0 || def_uses(prog, inner, 0) > 8 {
        return;
    }
    let (s_type, d_type) = (prog[insn].s_type, prog[inner].d_type);
    let same_type = s_type == d_type
        || (s_type, d_type) == (U32, S32)
            && matches!(outer_op, Op::Add | Op::Mul)
            && matches!(inner_op, Op::Abs | Op::Neg);
    let own = Modifier::from(inner_op);
    if !same_type || own.is_none() {
        return;
    }
    let src = *prog[inner].src_ref(0);
    let mut mods = own * src.mods;
    if outer_op == Op::Abs || prog[insn].src_ref(s).mods.has_abs() {
        mods = mods & Modifier(!Modifier::NEG_ABS.0);
    } else if outer_op == Op::Neg && mods.has_neg() {
        mods = mods & Modifier(!Modifier::NEG.0);
        prog[insn].op = mods.op();
        mods = mods & Modifier(!Modifier::ABS.0);
        if mods.is_none() {
            prog[insn].op = Op::Mov;
        }
    }
    if prog.is_mod_supported(insn, s, mods) {
        prog.set_src(insn, s, src.value());
        prog[insn].src_mut(s).mods *= mods;
    }
}
