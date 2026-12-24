// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{DataFile, DataType, InsnId, Op, Program, Tex, TexTarget, ValueId, sub_op};

/// Joins values that an instruction needs in consecutive registers.
///
/// A `merge` in front of the instruction makes one wide value from several operands, a `split`
/// behind it does the opposite with the results. A value can only be part of one of them, so
/// others get a copy.
#[doc(alias = "InsertConstraintsPass")]
pub fn insert(prog: &mut Program) {
    let mut constraints = Vec::new();
    for bb in prog.func.cfg.cfg_order() {
        let mut next = prog[bb].entry();
        while let Some(insn) = next {
            next = prog[insn].next();
            constrain(prog, insn, &mut constraints);
        }
    }
    for insn in constraints {
        if !matches!(prog[insn].op, Op::Merge | Op::Union) {
            continue;
        }
        let mut s = 0;
        while let Some(src) = prog[insn].src(s) {
            if prog[src].defs.is_empty() {
                let nop = prog.new_insn(Op::Nop, DataType::of_size(prog[src].reg.size.into()));
                prog.set_def(nop, 0, src);
                prog.insert_before(insn, nop);
            } else {
                insert_move(prog, insn, s, src);
            }
            s += 1;
        }
    }
}

fn constrain(prog: &mut Program, insn: InsnId, constraints: &mut Vec<InsnId>) {
    let op = prog[insn].op;
    match op {
        _ if op.is_tex_insn() => constrain_tex(prog, insn, constraints),
        Op::Export | Op::Store => {
            let mut left = prog[insn].d_type.size() as i32;
            let mut s = 1;
            while left > 0
                && let Some(src) = prog[insn].src(s)
            {
                left -= i32::from(prog[src].reg.size);
                s += 1;
            }
            condense_srcs(prog, insn, 1, s - 1, constraints);
        }
        Op::Load | Op::Vfetch => {
            condense_all_defs(prog, insn, constraints);
            for dim in 0..2 {
                if let Some(address) = prog[insn].indirect(0, dim)
                    && prog[insn].d_type.size() >= 8
                {
                    add_hazard(prog, insn, address);
                }
            }
        }
        Op::Union | Op::Merge | Op::Split => constraints.push(insn),
        _ => {}
    }
}

/// Adds a use of the address behind a load of 8 or more bytes, so that the result does not get the
/// register of the address, which the hardware cannot do.
#[doc(alias = "addHazard")]
fn add_hazard(prog: &mut Program, load: InsnId, address: ValueId) {
    let nop = prog.new_insn(Op::Nop, DataType::None);
    prog.set_src(nop, 0, address);
    prog.insert_after(load, nop);
}

/// Removes the components that nothing reads from the mask and from the results.
#[doc(alias = "textureMask")]
fn remove_unused_components(prog: &mut Program, insn: InsnId) {
    let Some(tex) = prog[insn].tex() else {
        return;
    };
    let old_mask = tex.tex.mask;
    let mut mask = 0;
    let mut defs = [None; 4];
    let (mut old, mut new) = (0, 0);
    for c in 0..4 {
        if old_mask & 1 << c == 0 {
            continue;
        }
        let def = prog[insn].def(old);
        if def.is_some_and(|def| prog[def].ref_count() != 0) {
            mask |= 1 << c;
            defs[new] = def;
            new += 1;
        }
        old += 1;
    }
    if let Some(tex) = prog[insn].tex_mut() {
        tex.tex.mask = mask;
    }
    for (d, def) in defs.into_iter().enumerate() {
        prog.set_def(insn, d, def);
    }
}

#[doc(alias = "condenseDefs")]
fn condense_all_defs(prog: &mut Program, insn: InsnId, constraints: &mut Vec<InsnId>) {
    let count = prog[insn]
        .def_values()
        .take_while(|&def| prog[def].in_file(DataFile::Gpr))
        .count();
    condense_defs(prog, insn, 0, count.saturating_sub(1), constraints);
}

/// Replaces the results `first` to `last` by one wide value and splits it behind the instruction.
fn condense_defs(
    prog: &mut Program,
    insn: InsnId,
    first: usize,
    last: usize,
    constraints: &mut Vec<InsnId>,
) {
    if first >= last {
        return;
    }
    let old: Vec<_> = prog[insn].defs()[first..=last].to_vec();
    let size = total_size(prog, old.iter().flatten());
    if size == 0 {
        return;
    }
    let wide = prog.new_lvalue(DataFile::Gpr);
    prog[wide].reg.size = size;
    let split = prog.new_insn(Op::Split, DataType::of_size(size.into()));
    prog.set_src(split, 0, wide);
    for (d, def) in old.into_iter().enumerate() {
        prog.set_def(split, d, def);
        prog.set_def(insn, first + d, None);
    }
    prog.set_def(insn, first, wide);

    let mut to = first + 1;
    let mut from = last + 1;
    while let Some(def) = prog[insn].def(from) {
        prog.set_def(insn, to, def);
        prog.set_def(insn, from, None);
        to += 1;
        from += 1;
    }
    let (cc, predicate) = (prog[insn].cc, prog[insn].predicate());
    prog.set_predicate(split, cc, predicate);
    prog.insert_after(insn, split);
    constraints.push(split);
}

/// Replaces the operands `first` to `last` by one wide value that is merged in front.
fn condense_srcs(
    prog: &mut Program,
    insn: InsnId,
    first: usize,
    last: usize,
    constraints: &mut Vec<InsnId>,
) {
    if first >= last {
        return;
    }
    let old: Vec<_> = (first..=last).map(|s| prog[insn].src(s)).collect();
    let size = total_size(prog, old.iter().flatten());
    if size == 0 {
        return;
    }
    let wide = prog.new_lvalue(DataFile::Gpr);
    prog[wide].reg.size = size;
    let extra = prog.take_extra_sources(insn, 0);
    let merge = prog.new_insn(Op::Merge, DataType::of_size(size.into()));
    prog.set_def(merge, 0, wide);
    for (s, src) in old.into_iter().enumerate() {
        prog.set_src(merge, s, src);
    }
    prog.move_sources(insn, last + 1, first as isize - last as isize);
    prog.set_src(insn, first, wide);
    prog.insert_before(insn, merge);
    prog.put_extra_sources(insn, 0, extra);
    constraints.push(merge);
}

fn total_size<'a>(prog: &Program, values: impl Iterator<Item = &'a ValueId>) -> u8 {
    values.fold(0, |size: u8, &value| {
        size.wrapping_add(prog[value].reg.size)
    })
}

/// Whether one of the short texture instructions can do this. They write their result to two pairs
/// of registers and take the operands from two pairs as well.
#[doc(alias = "isScalarTexGM107")]
fn is_scalar(op: Op, tex: &Tex) -> bool {
    use TexTarget::*;
    if tex.s_indirect_src >= 0
        || tex.r_indirect_src >= 0
        || tex.deriv_all
        || matches!(tex.mask, 5 | 6)
    {
        return false;
    }
    let target = tex.target;
    match op {
        Op::Tex if tex.use_offsets == 0 => match target {
            D1 | D2ArrayShadow => tex.level_zero,
            Cube => !tex.level_zero,
            D2 | D2Array | D2Shadow | D3 | Rect | RectShadow => true,
            _ => false,
        },
        Op::Txl if tex.use_offsets == 0 => {
            matches!(target, D2 | D2Shadow | Rect | RectShadow | Cube)
        }
        Op::Txf => match target {
            D1 => tex.use_offsets == 0,
            D2 | Rect => true,
            D2Array | D2Ms | D3 => tex.use_offsets == 0 && tex.level_zero,
            _ => false,
        },
        Op::Txg if tex.use_offsets <= 1 && matches!(tex.mask, 0x3 | 0xf) => {
            matches!(target, D2 | D2Ms | D2Shadow | Rect | RectShadow)
        }
        _ => false,
    }
}

#[doc(alias = "handleScalarTexGM107")]
fn constrain_scalar_tex(prog: &mut Program, insn: InsnId, constraints: &mut Vec<InsnId>) {
    let defs = prog.def_count(insn, 0xff);
    let srcs = prog.src_count(insn, 0xff);
    let op = prog[insn].op;
    let mut target = TexTarget::default();
    if let Some(tex) = prog[insn].tex_mut() {
        tex.tex.scalar = true;
        target = tex.tex.target;
    }
    if defs > 3 {
        condense_defs(prog, insn, 2, 3, constraints);
    }
    if defs > 1 {
        condense_defs(prog, insn, 0, 1, constraints);
    }
    if op == Op::Txf && target == TexTarget::D2Array {
        condense_srcs(prog, insn, 1, 2, constraints);
        return;
    }
    if srcs > 3 {
        condense_srcs(prog, insn, 2, 3, constraints);
    }
    if srcs > 2 {
        condense_srcs(prog, insn, 0, 1, constraints);
    }
}

#[doc(alias = "texConstraintGM107")]
fn constrain_tex(prog: &mut Program, insn: InsnId, constraints: &mut Vec<InsnId>) {
    let op = prog[insn].op;
    if op.is_texture() {
        remove_unused_components(prog, insn);
    }
    let Some(tex) = prog[insn].tex().map(|tex| tex.tex.clone()) else {
        return;
    };
    if is_scalar(op, &tex) {
        constrain_scalar_tex(prog, insn, constraints);
        return;
    }
    condense_all_defs(prog, insn, constraints);

    let target = tex.target;
    let (first, second);
    if op.is_surface() {
        first = target.dim() + usize::from(target.is_array() || target.is_cube());
        second = match op {
            Op::Sustb | Op::Sustp => 4,
            Op::Suredb | Op::Suredp if prog[insn].sub_op == sub_op::ATOM_CAS => 2,
            _ => 0,
        };
    } else if op == Op::Txq {
        first = prog.src_count_in_file(insn, 0xff) as usize;
        second = 0;
    } else {
        let mut coords = target.arg_count() - usize::from(target.is_ms());
        if op == Op::Txd {
            // The number of the texture and the offset are in the same registers.
            coords += usize::from(tex.r_indirect_src >= 0);
            coords += usize::from(!target.is_array() && tex.use_offsets != 0);
        }
        let srcs = prog.src_count_in_file(insn, 0xff) as usize;
        let others = srcs.saturating_sub(coords);
        if (1..3).contains(&others) {
            // The hardware reads four registers, so the unused ones must not be out of range.
            if prog[insn].src(srcs).is_some() {
                prog.move_sources(insn, srcs, 3 - others as isize);
            }
            for s in srcs..coords + 3 {
                let unused = prog.new_lvalue(DataFile::Gpr);
                prog.set_src(insn, s, unused);
            }
        }
        first = coords;
        second = if others == 0 { 0 } else { others.max(3) };
    }
    if first > 1 {
        condense_srcs(prog, insn, 0, first - 1, constraints);
    }
    if second > 1 {
        // The operands in front are one now.
        condense_srcs(prog, insn, 1, second, constraints);
    }
}

/// Copies an operand of a `merge` or `union`, unless it is the only use of a value that is not
/// part of another one.
#[doc(alias = "insertConstraintMove")]
fn insert_move(prog: &mut Program, insn: InsnId, s: usize, src: ValueId) {
    let Some(def) = prog[src].insn() else {
        return;
    };
    let from = prog[def].src(0);
    let from_file = prog.src_file(def, 0);
    let is_imm = prog[def].op == Op::Mov && from_file == DataFile::Immediate;
    let is_load = prog[def].op == Op::Load
        && from_file == DataFile::MemoryConst
        && !prog[def].src_ref(0).is_indirect(0);
    if prog[src].ref_count() == 1 && !prog[def].constrained_defs() {
        if is_imm || is_load {
            // It is cheap to do this again, so there is no need to keep a register for it.
            prog.remove(def);
            prog.insert_before(insn, def);
        }
        return;
    }
    let copy = prog.new_lvalue_like(src);
    let ty = DataType::of_size(prog[src].reg.size.into());
    let mov = prog.new_insn(if is_load { Op::Load } else { Op::Mov }, ty);
    prog.set_def(mov, 0, copy);
    prog.set_src(mov, 0, if is_imm || is_load { from } else { Some(src) });
    if let Some(predicate) = prog[def].predicate() {
        prog.set_predicate(mov, prog[def].cc, predicate);
    }
    prog.set_src(insn, s, copy);
    prog.insert_before(insn, mov);
    if let Some(result) = prog[insn].def(0) {
        prog[result].no_spill = true;
    }
}
