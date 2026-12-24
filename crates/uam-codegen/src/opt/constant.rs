// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Instructions with constant operands.

use std::ops::ControlFlow;

use uam_nv50::{
    Builder, CondCode, DataFile, DataType, InsnId, Modifier, Op, Program, Storage, ValueId, sub_op,
};

use super::origin;
use crate::build::Build;

const F32: DataType = DataType::F32;
const F64: DataType = DataType::F64;
const S32: DataType = DataType::S32;
const U32: DataType = DataType::U32;

struct Folder<'p> {
    prog: &'p mut Program,
    bld: Builder,
    folded: u32,
}

impl Build for Folder<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

/// What became of an instruction with one constant operand.
enum Folded {
    /// The instruction may have changed.
    Kept,
    /// Others do its work. This is the one that counts.
    Replaced(InsnId),
    /// Others do its work, and it does not count as folded.
    Removed,
}

/// Computes what is known already and simplifies instructions with one known operand.
#[doc(alias = "ConstantFolding")]
pub(super) fn fold(prog: &mut Program) {
    let mut pass = Folder {
        prog,
        bld: Builder::default(),
        folded: 0,
    };
    for _ in 0..2 {
        pass.folded = 0;
        pass.visit_insns(|pass, insn| {
            pass.visit(insn);
            ControlFlow::Continue(())
        });
        if pass.folded == 0 {
            break;
        }
    }
}

/// The bit that a calculation sets in a NaN that it passes on.
const QUIET: u32 = 1 << 22;

fn bits(value: f32) -> u64 {
    value.to_bits().into()
}

/// Two to the power of `exponent`.
fn power(exponent: i8) -> f32 {
    2f32.powi(exponent.into())
}

/// The number of bits up to the highest one that is set.
fn last_bit(value: u32) -> u32 {
    u32::BITS - value.leading_zeros()
}

/// Whether a number is 0 or a power of two.
fn is_pow2_or_zero(value: u64) -> bool {
    value.count_ones() <= 1
}

fn clamp_to_one(value: f32) -> f32 {
    if value > 0.0 { value.min(1.0) } else { 0.0 }
}

/// The value of a bit field of 32 bits with one number for the offset and the width.
fn extract(value: u32, field: u32, signed: bool) -> u32 {
    let (offset, width) = (field & 0xff, field >> 8 & 0xff);
    if width == 0 {
        return 0;
    }
    let (left, right) = if width + offset < 32 {
        (32 - width - offset, 32 - width)
    } else {
        (0, offset)
    };
    let value = value.wrapping_shl(left);
    if signed {
        (value as i32).wrapping_shr(right) as u32
    } else {
        value.wrapping_shr(right)
    }
}

fn multiply_high(ty: DataType, a: &Storage, b: &Storage) -> u32 {
    if ty == S32 {
        ((i64::from(a.s32()) * i64::from(b.s32())) >> 32) as u32
    } else {
        ((u64::from(a.u32()) * u64::from(b.u32())) >> 32) as u32
    }
}

impl Folder<'_> {
    fn visit(&mut self, insn: InsnId) {
        let prog = &*self.prog;
        if matches!(prog[insn].op, Op::Mov | Op::Call) {
            return;
        }
        match [0, 1, 2].map(|s| prog.src_immediate(insn, s)) {
            [Some(a), Some(b), Some(c)] => self.three(insn, &a, &b, &c),
            [Some(a), Some(b), None] => self.two(insn, a, b),
            [Some(a), None, _] => {
                if self.one(insn, &a, 0) {
                    return;
                }
            }
            [None, Some(b), _] => {
                if self.one(insn, &b, 1) {
                    return;
                }
            }
            [None, None, _] => {}
        }
        self.without_addend(insn);
    }

    /// Replaces an instruction by the copy of a constant.
    fn set_constant(&mut self, insn: InsnId, value: ValueId) {
        self.prog[insn].op = Op::Mov;
        self.prog.set_src(insn, 0, value);
        self.prog[insn].src_mut(0).mods = Modifier::NONE;
        self.prog.set_src(insn, 1, None);
    }

    /// Uses one of the operands as the first one, together with its modifier.
    fn use_first(&mut self, insn: InsnId, s: usize) {
        let src = *self.prog[insn].src_ref(s);
        self.prog.set_src_ref(insn, 0, src);
    }

    /// Lets an instruction only apply the modifier of its first operand.
    fn apply_modifier(&mut self, insn: InsnId) {
        let insn = &mut self.prog[insn];
        insn.op = insn.src_ref(0).mods.op();
        if insn.op != Op::Cvt {
            insn.src_mut(0).mods = Modifier::NONE;
        }
    }

    fn negate(&mut self, insn: InsnId, s: usize) {
        let src = self.prog[insn].src_mut(s);
        src.mods = src.mods ^ Modifier::NEG;
    }

    /// Computes an instruction with two operands, or the product of one with three.
    #[doc(alias = "expr")]
    fn two(&mut self, i: InsnId, mut a: Storage, mut b: Storage) {
        let insn = &self.prog[i];
        let (op, sub, mut ty) = (insn.op, insn.sub_op, insn.d_type);
        let result = match op {
            Op::Mad | Op::Fma | Op::Mul => {
                if insn.dnz && ty == F32 {
                    for number in [&mut a, &mut b] {
                        if !number.f32().is_finite() {
                            number.set_f32(0.0);
                        }
                    }
                }
                match ty {
                    F32 => bits(a.f32() * b.f32() * power(insn.post_factor)),
                    F64 => (a.f64() * b.f64()).to_bits(),
                    S32 | U32 if sub == sub_op::MUL_HIGH => multiply_high(ty, &a, &b).into(),
                    S32 | U32 => a.u32().wrapping_mul(b.u32()).into(),
                    _ => return,
                }
            }
            Op::Div => match ty {
                _ if b.u32() == 0 => 0,
                S32 => (a.s32().wrapping_div(b.s32()) as u32).into(),
                U32 => (a.u32() / b.u32()).into(),
                _ => return,
            },
            Op::Add => match ty {
                F32 => bits(a.f32() + b.f32()),
                F64 => (a.f64() + b.f64()).to_bits(),
                S32 | U32 => a.u32().wrapping_add(b.u32()).into(),
                _ => return,
            },
            Op::Sub => match ty {
                F32 => bits(a.f32() - b.f32()),
                F64 => (a.f64() - b.f64()).to_bits(),
                S32 | U32 => a.u32().wrapping_sub(b.u32()).into(),
                _ => return,
            },
            Op::Max | Op::Min => {
                let max = op == Op::Max;
                let first = match ty {
                    F32 if max => a.f32() > b.f32(),
                    F32 => a.f32() < b.f32(),
                    F64 if max => a.f64() > b.f64(),
                    F64 => a.f64() < b.f64(),
                    S32 => (a.s32() > b.s32()) == max,
                    U32 => (a.u32() > b.u32()) == max,
                    _ => return,
                };
                let chosen = if first { &a } else { &b };
                if ty == F64 {
                    chosen.u64()
                } else {
                    chosen.u32().into()
                }
            }
            Op::And => a.u64() & b.u64(),
            Op::Or => a.u64() | b.u64(),
            Op::Xor => a.u64() ^ b.u64(),
            Op::Shl => a.u32().wrapping_shl(b.u32()).into(),
            Op::Shr => match ty {
                S32 => (a.s32().wrapping_shr(b.u32()) as u32).into(),
                U32 => a.u32().wrapping_shr(b.u32()).into(),
                _ => return,
            },
            Op::Slct if a.u32() == b.u32() => a.u32().into(),
            Op::Extbf if b.u32() >> 8 & 0xff == 0 || matches!(ty, S32 | U32) => {
                let value = if sub == sub_op::EXTBF_REV {
                    a.u32().reverse_bits()
                } else {
                    a.u32()
                };
                extract(value, b.u32(), ty == S32).into()
            }
            Op::Popcnt => (a.u32() & b.u32()).count_ones().into(),
            Op::Pfetch => {
                ty = U32;
                a.u32().wrapping_add(b.u32()).into()
            }
            Op::Merge if ty.size() == 8 => u64::from(b.u32()) << 32 | u64::from(a.u32()),
            _ => return,
        };
        self.folded += 1;
        let value = self.prog.new_imm(ty, result);
        self.prog[i].src_mut(1).mods = Modifier::NONE;
        self.prog[i].post_factor = 0;
        self.set_constant(i, value);
        match op {
            Op::Mad | Op::Fma => self.add_to_product(i, value, ty),
            Op::Pfetch => self.prog[i].op = op,
            _ => {
                if self.prog[i].saturate {
                    self.prog[i].op = Op::Sat;
                    let constant = self.prog[value].reg;
                    self.unary(i, &constant);
                }
            }
        }
        self.prog[i].sub_op = 0;
    }

    /// Adds the last operand to a product that is known.
    fn add_to_product(&mut self, i: InsnId, product: ValueId, ty: DataType) {
        self.bld.set_position(self.prog, i, false);
        self.prog[i].op = Op::Add;
        self.prog[i].dnz = false;
        // The original passes the type in place of the size.
        let dst = self.bld.ssa(self.prog, ty as u32, DataFile::Gpr);
        self.bld.mk_mov(self.prog, dst, product, ty);
        self.prog.set_src(i, 1, dst);
        self.use_first(i, 2);
        self.prog.set_src(i, 2, None);
        let product = self.prog[product].reg;
        if let Some(addend) = self.prog.src_immediate(i, 0) {
            self.two(i, addend, product);
        } else {
            self.one(i, &product, 1);
        }
    }

    #[doc(alias = "expr")]
    fn three(&mut self, i: InsnId, a: &Storage, b: &Storage, c: &Storage) {
        let insn = &self.prog[i];
        let ty = insn.d_type;
        let result = match insn.op {
            Op::Insbf => {
                let (offset, width) = (b.u32() & 0xff, b.u32() >> 8 & 0xff);
                let mask = 1u32.wrapping_shl(width).wrapping_sub(1);
                let mask = mask.wrapping_shl(offset);
                (a.u32().wrapping_shl(offset) & mask | c.u32() & !mask).into()
            }
            Op::Mad | Op::Fma => match ty {
                // If the product is NaN too, the original takes the addend.
                F32 if c.f32().is_nan() => (c.u32() | QUIET).into(),
                F32 => bits(a.f32() * b.f32() * power(insn.post_factor) + c.f32()),
                F64 => (a.f64() * b.f64() + c.f64()).to_bits(),
                S32 | U32 => {
                    let product = if insn.sub_op == sub_op::MUL_HIGH {
                        multiply_high(ty, a, b)
                    } else {
                        a.u32().wrapping_mul(b.u32())
                    };
                    product.wrapping_add(c.u32()).into()
                }
                _ => return,
            },
            Op::Shladd => a.u32().wrapping_shl(b.u32()).wrapping_add(c.u32()).into(),
            _ => return,
        };
        self.folded += 1;
        let value = self.prog.new_imm(ty, result);
        for s in 1..3 {
            self.prog[i].src_mut(s).mods = Modifier::NONE;
        }
        self.set_constant(i, value);
        self.prog.set_src(i, 2, None);
    }

    /// Computes a function of one number.
    fn unary(&mut self, i: InsnId, value: &Storage) {
        if self.prog[i].d_type != F32 {
            return;
        }
        let value = value.f32();
        let result = match self.prog[i].op {
            Op::Neg => -value,
            Op::Abs => value.abs(),
            Op::Sat => clamp_to_one(value),
            Op::Rcp => 1.0 / value,
            Op::Rsq => 1.0 / value.sqrt(),
            Op::Lg2 => value.log2(),
            Op::Ex2 => value.exp2(),
            Op::Sin => value.sin(),
            Op::Cos => value.cos(),
            Op::Sqrt => value.sqrt(),
            Op::Presin | Op::Preex2 => value,
            _ => return,
        };
        self.prog[i].op = Op::Mov;
        let result = self.prog.new_imm_f32(result);
        self.prog.set_src(i, 0, result);
        self.prog[i].src_mut(0).mods = Modifier::NONE;
    }

    /// Removes the addend when it is 0.
    #[doc(alias = "opnd3")]
    fn without_addend(&mut self, i: InsnId) {
        let op = match self.prog[i].op {
            Op::Mad | Op::Fma => Op::Mul,
            Op::Shladd => Op::Shl,
            _ => return,
        };
        let addend = self.prog.src_immediate(i, 2);
        if addend.is_some_and(|addend| addend.is_integer(0)) {
            self.prog[i].op = op;
            self.prog.set_src(i, 2, None);
            self.folded += 1;
        }
    }

    /// Simplifies an instruction with the constant operand `s`. Returns whether it is gone.
    #[doc(alias = "opnd")]
    fn one(&mut self, i: InsnId, imm: &Storage, s: usize) -> bool {
        let op = self.prog[i].op;
        let folded = match op {
            Op::Split => self.split(i, imm),
            Op::Mul => self.product(i, imm, s),
            Op::Fma | Op::Mad => self.product_and_sum(i, imm, s),
            Op::Sub | Op::Add => self.sum(i, imm, s),
            Op::Div if s == 1 => self.quotient(i, imm),
            Op::Mod if s == 1 => self.remainder(i, imm),
            Op::Set => self.comparison(i, imm, s),
            Op::And => self.mask(i, imm, s),
            Op::Shl if s == 1 => self.shift(i, imm),
            Op::Abs
            | Op::Neg
            | Op::Sat
            | Op::Lg2
            | Op::Rcp
            | Op::Sqrt
            | Op::Rsq
            | Op::Presin
            | Op::Sin
            | Op::Cos
            | Op::Preex2
            | Op::Ex2 => {
                self.unary(i, imm);
                Some(Folded::Kept)
            }
            Op::Bfind => self.highest_bit(i, imm),
            Op::Popcnt if self.prog[i].src(1).is_none() => {
                let count = self.prog.new_imm_u32(imm.u32().count_ones());
                self.prog.set_src(i, 0, count);
                self.prog[i].op = Op::Mov;
                Some(Folded::Kept)
            }
            Op::Cvt => self.conversion(i, imm),
            _ => None,
        };
        let (new, removed) = match folded {
            None => return false,
            Some(Folded::Kept) => (i, false),
            Some(Folded::Replaced(new)) => (new, true),
            Some(Folded::Removed) => {
                self.prog.delete_insn(i);
                return true;
            }
        };
        if removed {
            self.prog.delete_insn(i);
        }
        if self.prog[new].op == Op::Mov && self.prog[new].saturate {
            self.prog[new].saturate = false;
            self.prog[new].op = Op::Sat;
            if let Some(value) = self.prog.src_immediate(new, 0) {
                self.unary(new, &value);
            }
        }
        if self.prog[new].op != op {
            self.folded += 1;
        }
        removed
    }

    fn split(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        self.bld.set_position(self.prog, i, false);
        let defs: Vec<_> = self.prog[i].def_values().collect();
        let width = u32::from(self.prog[*defs.first()?].reg.size) * 8;
        let mut value = imm.u64();
        let mut new = i;
        for def in defs {
            new = self.mov(def, (value & ((1 << width) - 1)) as u32);
            value = value.checked_shr(width).unwrap_or(0);
        }
        Some(Folded::Replaced(new))
    }

    /// Combines a product with another one that has a constant factor as well.
    #[doc(alias = "tryCollapseChainedMULs")]
    fn collapse_products(&mut self, i: InsnId, s: usize, imm: &Storage) {
        let prog = &mut *self.prog;
        let t = 1 - s;
        let factor = imm.f32() * power(prog[i].post_factor);
        let is_product =
            |prog: &Program, insn: InsnId| prog[insn].op == Op::Mul && prog[insn].d_type == F32;
        let (Some(other), Some(result)) = (prog[i].src(t), prog[i].def(0)) else {
            return;
        };
        let inner = prog[other].insn().filter(|&inner| {
            prog[other].ref_count() == 1
                && prog[i].src_ref(t).mods.is_none()
                && is_product(prog, inner)
                && !prog[inner].saturate
        });
        if let Some(inner) = inner {
            let constant = (0..2).find_map(|s| Some((s, prog.src_immediate(inner, s)?)));
            if let Some((s, constant)) = constant {
                self.bld.set_position(prog, inner, false);
                let product = self.load_imm_f32(factor * constant.f32());
                self.prog.set_src(inner, s, product);
                self.prog[inner].src_mut(s).mods = Modifier::NONE;
            } else if let Some(post_factor) = Op::Mul.post_multiply(factor) {
                prog[inner].post_factor = post_factor;
                if factor < 0.0 {
                    prog[inner].src_mut(0).mods *= Modifier::NEG;
                }
            } else {
                return;
            }
            let prog = &mut *self.prog;
            prog.replace_def(i, 0, other, Modifier::NONE, false);
            prog[inner].saturate = prog[i].saturate;
            return;
        }
        if prog[result].ref_count() != 1 || prog[i].saturate {
            return;
        }
        let Some(outer) = prog[result].uses()[0].insn() else {
            return;
        };
        let s = usize::from(prog[outer].src(0) != Some(result));
        if !is_product(prog, outer)
            || !prog[outer].src_ref(s).mods.is_none()
            || prog.src_immediate(outer, 1 - s).is_some()
        {
            return;
        }
        if let Some(post_factor) = Op::Mul.post_multiply(factor) {
            let src = *prog[i].src_ref(t);
            prog[outer].post_factor = post_factor;
            prog.set_src_ref(outer, s, src);
            if factor < 0.0 {
                prog[outer].src_mut(s).mods *= Modifier::NEG;
            }
        }
    }

    fn product(&mut self, i: InsnId, imm: &Storage, s: usize) -> Option<Folded> {
        let t = 1 - s;
        let ty = self.prog[i].d_type;
        if ty == F32 && !self.prog[i].precise {
            self.collapse_products(i, s, imm);
        }
        let post_factor = self.prog[i].post_factor;
        if self.prog[i].sub_op == sub_op::MUL_HIGH {
            return Some(self.high_product(i, imm, t));
        }
        if imm.is_integer(0) {
            let zero = self.prog.new_imm_u32(0);
            self.prog[i].post_factor = 0;
            self.set_constant(i, zero);
        } else if post_factor == 0 && (imm.is_integer(1) || imm.is_integer(-1)) {
            if imm.is_negative() {
                self.negate(i, t);
            }
            if s == 0 {
                self.use_first(i, 1);
                self.prog[i].src_mut(1).mods = Modifier::NONE;
            }
            self.apply_modifier(i);
            self.prog.set_src(i, 1, None);
        } else if post_factor == 0 && (imm.is_integer(2) || imm.is_integer(-2)) {
            if imm.is_negative() {
                self.negate(i, t);
            }
            self.prog[i].op = Op::Add;
            self.prog[i].dnz = false;
            let src = *self.prog[i].src_ref(t);
            self.prog.set_src_ref(i, s, src);
        } else if !ty.is_float() && self.prog[i].src_ref(t).mods.is_none() {
            if self.multiply(i, t, imm, None) {
                return Some(Folded::Removed);
            }
        } else if post_factor != 0 && self.prog[i].s_type == F32 {
            let factor = self.prog.new_imm_f32(imm.f32() * power(post_factor));
            self.prog.set_src(i, s, factor);
            self.prog[i].post_factor = 0;
        }
        Some(Folded::Kept)
    }

    /// Simplifies the upper half of a product.
    fn high_product(&mut self, i: InsnId, imm: &Storage, t: usize) -> Folded {
        if imm.is_integer(1) && self.prog[i].d_type == S32 {
            self.bld.set_position(self.prog, i, false);
            let (dst, src) = (self.prog[i].def(0), self.prog[i].src(t));
            return match dst {
                Some(dst) => Folded::Replaced(self.set(CondCode::LT, [S32, S32], dst, src, 0)),
                None => Folded::Removed,
            };
        }
        if imm.is_integer(0) || imm.is_integer(1) {
            self.prog[i].sub_op = 0;
            let zero = self.prog.new_imm_u32(0);
            self.set_constant(i, zero);
        } else if !imm.is_negative() && imm.is_pow2() {
            let mut shift = *imm;
            shift.apply_log2();
            self.prog[i].op = Op::Shr;
            self.prog[i].sub_op = 0;
            self.use_first(i, t);
            let shift = self.prog.new_imm_u32(32u32.wrapping_sub(shift.u32()));
            self.prog.set_src(i, 1, shift);
            self.prog[i].src_mut(1).mods = Modifier::NONE;
        }
        Folded::Kept
    }

    fn product_and_sum(&mut self, i: InsnId, imm: &Storage, s: usize) -> Option<Folded> {
        let t = 1 - s;
        let insn = &self.prog[i];
        if imm.is_integer(0) {
            self.use_first(i, 2);
            self.prog.set_src(i, 1, None);
            self.prog.set_src(i, 2, None);
            self.apply_modifier(i);
        } else if insn.sub_op != sub_op::MUL_HIGH && (imm.is_integer(1) || imm.is_integer(-1)) {
            if imm.is_negative() {
                self.negate(i, t);
            }
            if s == 0 {
                self.use_first(i, 1);
            }
            let addend = *self.prog[i].src_ref(2);
            self.prog.set_src_ref(i, 1, addend);
            self.prog.set_src(i, 2, None);
            self.prog[i].dnz = false;
            self.prog[i].op = Op::Add;
        } else if !insn.d_type.is_float()
            && insn.sub_op == 0
            && insn.src_ref(t).mods.is_none()
            && insn.src_ref(2).mods.is_none()
        {
            let addend = insn.src(2);
            if self.multiply(i, t, imm, addend) {
                return Some(Folded::Removed);
            }
        }
        Some(Folded::Kept)
    }

    /// Multiplies integers by a constant with something faster, if there is a way.
    #[doc(alias = "createMul")]
    fn multiply(&mut self, i: InsnId, s: usize, imm: &Storage, addend: Option<ValueId>) -> bool {
        self.bld.set_position(self.prog, i, false);
        let (ty, def, value) = {
            let insn = &self.prog[i];
            (insn.d_type, insn.def(0), insn.src(s))
        };
        let factor = if ty.size() == 8 {
            imm.s64()
        } else {
            imm.s32().into()
        };
        let abs = factor.unsigned_abs();
        if factor >= 0 && is_pow2_or_zero(abs) {
            let shift = abs.checked_ilog2().unwrap_or(0);
            if addend.is_some() {
                let product = self.bld.ssa(self.prog, ty.size(), DataFile::Gpr);
                self.op2(Op::Shl, ty, product, value, shift);
                self.op2(Op::Add, ty, def, product, addend);
            } else {
                self.op2(Op::Shl, ty, def, value, shift);
            }
            return true;
        }
        if ty.size() != 4 {
            return false;
        }
        let subtract = is_pow2_or_zero(abs + 1);
        if subtract || is_pow2_or_zero(abs - 1) {
            let shift = if subtract { abs + 1 } else { abs - 1 };
            let shift = shift.checked_ilog2().unwrap_or(0);
            let product = addend.map(|_| self.ssa()).or(def);
            let insn = self.op3(Op::Shladd, U32, product, value, shift, value);
            if factor < 0 {
                self.prog[insn].src_mut(0).mods = Modifier::NEG;
            }
            if subtract {
                self.prog[insn].src_mut(2).mods = Modifier::NEG;
            }
            if addend.is_some() {
                self.op2(Op::Add, U32, def, product, addend);
            }
            return true;
        }
        if !(0..=0xffff).contains(&factor) {
            return false;
        }
        let factor = factor as u32;
        let low = self.ssa();
        let factor_low = self.imm(factor);
        let addend = addend.unwrap_or_else(|| self.imm(0));
        self.op3(Op::Xmad, U32, low, value, factor_low, addend);
        let insn = self.op3(Op::Xmad, U32, def, value, factor, low);
        self.prog[insn].sub_op = sub_op::XMAD_PSL | sub_op::xmad_h1(0);
        true
    }

    fn sum(&mut self, i: InsnId, imm: &Storage, s: usize) -> Option<Folded> {
        let insn = &self.prog[i];
        let is_sub = insn.op == Op::Sub;
        let is_wide_negation = is_sub && s == 0 && insn.d_type.size() == 8;
        if !imm.is_integer(0) || is_wide_negation && !insn.d_type.is_float() || insn.uses_flags() {
            return Some(Folded::Kept);
        }
        if s == 0 {
            self.use_first(i, 1);
            if is_sub {
                self.negate(i, 0);
            }
        }
        self.prog.set_src(i, 1, None);
        self.apply_modifier(i);
        Some(Folded::Kept)
    }

    fn quotient(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        let insn = &self.prog[i];
        let (ty, def, value) = (insn.d_type, insn.def(0), insn.src(0));
        if !matches!(ty, S32 | U32) {
            return Some(Folded::Kept);
        }
        self.bld.set_position(self.prog, i, false);
        match imm.u32() {
            0 => {}
            1 => {
                self.prog[i].op = Op::Mov;
                self.prog.set_src(i, 1, None);
            }
            divisor if ty == U32 && imm.is_pow2() => {
                self.prog[i].op = Op::Shr;
                let shift = self.imm(divisor.ilog2());
                self.prog.set_src(i, 1, shift);
            }
            divisor if ty == U32 => return Some(self.unsigned_quotient(def, value, divisor)),
            u32::MAX => {
                self.prog[i].op = Op::Neg;
                self.prog.set_src(i, 1, None);
            }
            _ => return Some(self.signed_quotient(def, value, imm.s32())),
        }
        Some(Folded::Kept)
    }

    /// Divides by a number that is neither 0 nor a power of two by multiplying.
    fn unsigned_quotient(
        &mut self,
        def: Option<ValueId>,
        value: Option<ValueId>,
        divisor: u32,
    ) -> Folded {
        let log = divisor.ilog2() + 1;
        let divisor = u64::from(divisor);
        let factor = (((1 << log) - divisor) << 32) / divisor + 1;
        let [high, rest] = [self.ssa(), self.ssa()];
        let factor = self.load_imm(factor as u32);
        let mul = self.op2(Op::Mul, U32, high, value, factor);
        self.prog[mul].sub_op = sub_op::MUL_HIGH;
        self.op2(Op::Sub, U32, rest, value, high);
        let half = self.ssa_op2(Op::Shr, U32, rest, 1);
        let sum = self.ssa();
        let new = self.op2(Op::Add, U32, sum, high, half);
        self.op2(Op::Shr, U32, def, sum, log - 1);
        Folded::Replaced(new)
    }

    /// Divides by a number that is neither 0, 1 nor -1 by multiplying.
    fn signed_quotient(
        &mut self,
        def: Option<ValueId>,
        value: Option<ValueId>,
        divisor: i32,
    ) -> Folded {
        let abs = divisor.unsigned_abs();
        let log = abs.next_power_of_two().ilog2();
        let factor = (1u64 << (32 + log - 1)) / u64::from(abs) + 1;
        let [high, shifted] = [self.ssa(), self.ssa()];
        let factor = self.load_imm(factor as u32);
        let mad = self.op3(Op::Mad, S32, high, value, factor, value);
        self.prog[mad].sub_op = sub_op::MUL_HIGH;
        let quotient = if log > 1 {
            self.op2(Op::Shr, S32, shifted, high, log - 1);
            shifted
        } else {
            high
        };
        let sign = self.ssa();
        self.set(CondCode::LT, [S32, S32], sign, value, 0);
        let dst = if divisor < 0 { Some(self.ssa()) } else { def };
        let new = self.op2(Op::Sub, U32, dst, quotient, sign);
        if divisor < 0 {
            // The original does not use the difference here.
            self.op1(Op::Neg, S32, def, quotient);
        }
        Folded::Replaced(new)
    }

    fn remainder(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        let insn = &self.prog[i];
        let (ty, def) = (insn.s_type, insn.def(0));
        let (value, divisor) = (insn.src(0), insn.src(1));
        self.bld.set_position(self.prog, i, false);
        if !imm.is_pow2() {
            let quotient = self.ssa_op2(Op::Div, ty, value, divisor);
            let product = self.ssa_op2(Op::Mul, ty, quotient, divisor);
            let new = self.op2(Op::Add, ty, def, value, product);
            self.prog[new].src_mut(1).mods = Modifier::NEG;
            return Some(Folded::Replaced(new));
        }
        let mask = imm.u32().wrapping_sub(1);
        match ty {
            U32 => {
                self.prog[i].op = Op::And;
                let mask = self.load_imm(mask);
                self.prog.set_src(i, 1, mask);
                Some(Folded::Kept)
            }
            S32 => {
                let abs = self.ssa_op1(Op::Abs, S32, value);
                let is_negative = self.ssa_in(DataFile::Predicate);
                let zero = self.load_imm(0);
                self.set(CondCode::LT, [S32, S32], is_negative, value, zero);
                let rest = self.ssa();
                let mask = self.load_imm(mask);
                self.op2(Op::And, U32, rest, abs, mask);
                let negative = self.ssa();
                let insn = self.op1(Op::Neg, S32, negative, rest);
                self.prog.set_predicate(insn, CondCode::P, is_negative);
                let positive = self.ssa();
                let insn = self.op1(Op::Mov, S32, positive, rest);
                self.prog.set_predicate(insn, CondCode::NOT_P, is_negative);
                let new = self.op2(Op::Union, S32, def, negative, positive);
                Some(Folded::Replaced(new))
            }
            _ => Some(Folded::Kept),
        }
    }

    /// The comparison that a value is the result of, through copies and conversions to 1.0.
    #[doc(alias = "findOriginForTestWithZero")]
    fn tested_comparison(&self, mut value: ValueId) -> Option<InsnId> {
        loop {
            let origin = self.prog[value].insn()?;
            let insn = &self.prog[origin];
            let s = match insn.op {
                Op::Slct => return None,
                op if op.is_cmp() => return Some(origin),
                Op::Mov => 0,
                Op::And => {
                    let constants = [0, 1].map(|s| self.prog.src_immediate(origin, s));
                    let (s, one) = match constants {
                        [Some(one), _] => (1, one),
                        [None, Some(one)] => (0, one),
                        _ => return None,
                    };
                    if one.f32() != 1.0 || !insn.src_ref(s).mods.is_none() {
                        return None;
                    }
                    s
                }
                _ => return None,
            };
            value = insn.src(s)?;
        }
    }

    /// Compares directly instead of comparing the result of a comparison with 0.
    fn comparison(&mut self, i: InsnId, imm: &Storage, s: usize) -> Option<Folded> {
        let t = 1 - s;
        if imm.u32() != 0 {
            return None;
        }
        let inner = self.tested_comparison(self.prog[i].src(t)?)?;
        let cc = self.prog[inner].cmp()?;
        let mut zero_cc = CondCode(self.prog[i].cmp()?.0 & !CondCode::U.0);
        let is_reversed = [
            s == 0,
            self.prog[i].src_ref(t).mods.has_neg(),
            self.prog[i].s_type == S32,
        ];
        for _ in is_reversed.iter().filter(|&&reversed| reversed) {
            zero_cc = zero_cc.reverse();
        }
        let cc = match zero_cc {
            CondCode::LT => CondCode::FL,
            CondCode::GE => CondCode::TR,
            CondCode::EQ | CondCode::LE => cc.inverse(),
            CondCode::GT | CondCode::NE => cc,
            _ => return None,
        };
        let (op, s_type) = (self.prog[inner].op, self.prog[inner].s_type);
        self.prog[i].op = op;
        self.prog[i].set_cmp(cc);
        for s in 0..3 {
            if self.prog[inner].src(s).is_some() {
                let src = *self.prog[inner].src_ref(s);
                self.prog.set_src_ref(i, s, src);
            }
        }
        self.prog[i].s_type = s_type;
        Some(Folded::Kept)
    }

    /// Lets an instruction only copy the operand `t`.
    fn copy_operand(&mut self, i: InsnId, t: usize) {
        self.prog[i].op = Op::Mov;
        self.prog.set_src(i, 1 - t, None);
        if t == 1 {
            let value = self.prog[i].src(1);
            self.prog.set_src(i, 0, value);
            self.prog.set_src(i, 1, None);
        }
    }

    fn mask(&mut self, i: InsnId, imm: &Storage, s: usize) -> Option<Folded> {
        let t = 1 - s;
        let mask = imm.u32();
        if mask == 0 {
            let zero = self.prog.new_imm_u32(0);
            self.set_constant(i, zero);
            return Some(Folded::Kept);
        }
        if mask == u32::MAX {
            self.prog[i].op = self.prog[i].src_ref(t).mods.op();
            if t == 1 {
                self.use_first(i, 1);
            }
            self.prog.set_src(i, 1, None);
            return Some(Folded::Kept);
        }
        let mods = self.prog[i].src_ref(t).mods;
        let inner = origin(self.prog, i, t)?;
        if self.prog[inner].op.is_cmp() {
            if self.prog[inner].op == Op::Slct
                || super::def_uses(self.prog, inner, 0) > 1
                || imm.f32() != 1.0
                || self.prog[inner].d_type != U32
            {
                return None;
            }
            self.prog[inner].d_type = F32;
            if !mods.is_none() {
                self.prog[i].src_mut(t).mods = Modifier::NONE;
                let cc = self.prog[inner].cmp()?.inverse();
                self.prog[inner].set_cmp(cc);
            }
            self.copy_operand(i, t);
            return Some(Folded::Kept);
        }
        let Some(shift) = self.prog.src_immediate(inner, 1).filter(|_| mods.is_none()) else {
            return Some(Folded::Kept);
        };
        let (shift, below) = (shift.u32(), !mask);
        match self.prog[inner].op {
            Op::Shr if is_pow2_or_zero(mask.wrapping_add(1).into()) => {
                let value = self.prog[inner].src(0);
                self.prog[i].op = Op::Extbf;
                self.prog.set_src(i, 0, value);
                let field = self.prog.new_imm_u32(last_bit(mask) << 8 | shift);
                self.prog.set_src(i, 1, field);
            }
            Op::Shl if is_pow2_or_zero((below + 1).into()) && last_bit(below) <= shift => {
                self.copy_operand(i, t);
            }
            _ => {}
        }
        Some(Folded::Kept)
    }

    /// Combines a shift to the left with what is in front of it.
    fn shift(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        if !self.prog[i].src_ref(0).mods.is_none() {
            return Some(Folded::Kept);
        }
        let shift = imm.u32();
        let inner = origin(self.prog, i, 0)?;
        let [first, second] = [0, 1].map(|s| self.prog.src_immediate(inner, s));
        let op = self.prog[inner].op;
        let is_float = self.prog[inner].d_type.is_float();
        self.bld.set_position(self.prog, i, false);
        match op {
            Op::Shl => {
                if let Some(other) = second {
                    let value = self.prog[inner].src(0);
                    self.prog.set_src(i, 0, value);
                    let shift = self.load_imm(shift.wrapping_add(other.u32()));
                    self.prog.set_src(i, 1, shift);
                }
            }
            Op::Shr => {
                if second.is_some_and(|other| other.u32() == shift) {
                    let value = self.prog[inner].src(0);
                    self.prog[i].op = Op::And;
                    self.prog.set_src(i, 0, value);
                    let mask = self.load_imm(!1u32.wrapping_shl(shift).wrapping_sub(1));
                    self.prog.set_src(i, 1, mask);
                }
            }
            Op::Mul if !is_float => {
                let (factor, other) = match (first, second) {
                    (_, Some(factor)) => (factor, 0),
                    (Some(factor), None) => (factor, 1),
                    _ => return None,
                };
                let value = self.prog[inner].src(other);
                self.prog[i].op = Op::Mul;
                self.prog.set_src(i, 0, value);
                let factor = self.load_imm(factor.u32().wrapping_shl(shift));
                self.prog.set_src(i, 1, factor);
            }
            Op::Sub | Op::Add if !is_float => {
                let (addend, s) = match (first, second) {
                    (Some(addend), _) if op == Op::Add => (addend, 0),
                    (_, Some(addend)) => (addend, 1),
                    _ => return None,
                };
                let other = *self.prog[inner].src_ref(1 - s);
                if !other.mods.is_none() {
                    return None;
                }
                self.prog[i].op = op;
                let addend = self.load_imm(addend.u32().wrapping_shl(shift));
                self.prog.set_src(i, s, addend);
                let def = self.prog[i].def(0)?;
                let def = self.prog[def].reg;
                let shifted = self.bld.ssa(self.prog, def.size.into(), def.file);
                let ty = self.prog[i].d_type;
                self.op2(Op::Shl, ty, shifted, other.value(), shift);
                self.prog.set_src(i, 1 - s, shifted);
            }
            _ => return None,
        }
        Some(Folded::Kept)
    }

    fn highest_bit(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        let value = match self.prog[i].d_type {
            S32 if imm.s32() < 0 => !imm.u32(),
            S32 | U32 => imm.u32(),
            _ => return None,
        };
        let mut bit = last_bit(value).wrapping_sub(1);
        if self.prog[i].sub_op == sub_op::BFIND_SAMT && value != 0 {
            bit = 31 - bit;
        }
        self.bld.set_position(self.prog, i, false);
        let bit = self.imm(bit);
        self.prog.set_src(i, 0, bit);
        self.prog.set_src(i, 1, None);
        self.prog[i].op = Op::Mov;
        self.prog[i].sub_op = 0;
        Some(Folded::Kept)
    }

    fn conversion(&mut self, i: InsnId, imm: &Storage) -> Option<Folded> {
        let insn = &self.prog[i];
        if insn.sub_op != 0 {
            return None;
        }
        let saturate = insn.saturate;
        let value = match insn.s_type {
            DataType::F32 => None,
            DataType::S32 => Some(i64::from(imm.s32())),
            DataType::U32 => Some(i64::from(imm.u32())),
            DataType::S16 => Some(i64::from(imm.s16())),
            DataType::U16 => Some(i64::from(imm.u16())),
            _ => return None,
        };
        let (min, max) = match insn.d_type {
            DataType::U16 => (0, u16::MAX.into()),
            DataType::S16 => (i16::MIN.into(), i16::MAX.into()),
            DataType::U32 => (0, u32::MAX.into()),
            DataType::S32 => (i32::MIN.into(), i32::MAX.into()),
            DataType::F32 => (0, 0),
            _ => return None,
        };
        let result = match (insn.d_type, value) {
            (DataType::F32, None) if saturate => clamp_to_one(imm.f32()).to_bits(),
            (DataType::F32, None) => imm.u32(),
            (DataType::F32, Some(_)) => match insn.s_type {
                DataType::U32 => imm.u32() as f32,
                DataType::S32 => imm.s32() as f32,
                DataType::U16 => imm.u16().into(),
                _ => imm.s16().into(),
            }
            .to_bits(),
            (_, None) => {
                let mut value = imm.f32();
                if saturate {
                    let (min, max) = (min as f32, max as f32);
                    value = if value > min { value.min(max) } else { min };
                }
                (if value > 0.0 {
                    value + 0.5
                } else {
                    value - 0.5
                }) as i32 as u32
            }
            (ty, Some(value)) => {
                // The original has the limit of a signed number here.
                let is_signed = matches!(insn.s_type, DataType::S32 | DataType::S16);
                let max = if ty == U32 && is_signed {
                    i32::MAX.into()
                } else {
                    max
                };
                let value = if saturate {
                    value.clamp(min, max)
                } else {
                    value
                };
                value as u32
            }
        };
        let result = match insn.d_type {
            DataType::U16 => result & 0xffff,
            DataType::S16 => i32::from(result as i16) as u32,
            _ => result,
        };
        let ty = insn.d_type;
        self.bld.set_position(self.prog, i, true);
        let result = self.imm(result);
        self.prog.set_src(i, 0, result);
        self.prog[i].src_mut(0).mods = Modifier::NONE;
        self.prog[i].set_type(ty, ty);
        self.prog[i].op = Op::Mov;
        self.prog[i].saturate = false;
        Some(Folded::Kept)
    }
}
