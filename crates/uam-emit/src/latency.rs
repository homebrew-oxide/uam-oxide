// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_nv50::{DataType, InsnId, Op, OpClass, Program, SysVal};

/// Whether the instruction can keep an operand for the next one, which saves reading it again.
#[doc(alias = "isReuseSupported")]
pub fn can_reuse_operands(op: Op) -> bool {
    match op.class() {
        OpClass::Arith | OpClass::Compare | OpClass::Logic | OpClass::Move | OpClass::Shift => true,
        OpClass::Bitfield => matches!(op, Op::Insbf | Op::Extbf),
        _ => false,
    }
}

/// Whether the instruction takes a number of cycles that is not known, so that others have to wait
/// for a barrier instead.
#[doc(alias = "isBarrierRequired")]
pub fn needs_barrier(prog: &Program, id: InsnId) -> bool {
    let insn = &prog[id];
    if insn.d_type == DataType::F64 || insn.s_type == DataType::F64 {
        return true;
    }
    match insn.op.class() {
        OpClass::Atomic | OpClass::Load | OpClass::Store | OpClass::Surface | OpClass::Texture => {
            true
        }
        OpClass::Sfu => matches!(
            insn.op,
            Op::Cos
                | Op::Ex2
                | Op::Lg2
                | Op::Linterp
                | Op::Pinterp
                | Op::Rcp
                | Op::Rsq
                | Op::Sin
                | Op::Sqrt
        ),
        OpClass::Bitfield => matches!(insn.op, Op::Bfind | Op::Popcnt),
        OpClass::Control => matches!(insn.op, Op::Emit | Op::Restart),
        OpClass::Other => match insn.op {
            Op::Afetch | Op::Pfetch | Op::Pixld | Op::Shfl => true,
            Op::Rdsv => !reads_clock(prog, id),
            _ => false,
        },
        OpClass::Arith => matches!(insn.op, Op::Mul | Op::Mad) && !insn.d_type.is_float(),
        OpClass::Convert => !converts_predicate(prog, id),
        _ => false,
    }
}

/// Whether result or operand is a predicate, for all instructions that convert.
fn converts_predicate(prog: &Program, insn: InsnId) -> bool {
    use uam_nv50::DataFile::Predicate;
    prog.def_file(insn, 0) == Predicate || prog.src_file(insn, 0) == Predicate
}

/// The clock can be read by a faster instruction than the other system values.
#[doc(alias = "isCS2RSV")]
pub fn reads_clock(prog: &Program, insn: InsnId) -> bool {
    prog[insn]
        .src(0)
        .is_some_and(|src| prog[src].reg.sv().0 == SysVal::Clock)
}

/// The number of cycles until the result can be read.
#[doc(alias = "getLatency")]
pub fn latency(prog: &Program, id: InsnId) -> i32 {
    let insn = &prog[id];
    match insn.op {
        Op::Emit | Op::Export | Op::Pixld | Op::Restart | Op::Store | Op::Sustb | Op::Sustp => 1,
        Op::Shfl => 2,
        Op::Add
        | Op::And
        | Op::Extbf
        | Op::Fma
        | Op::Insbf
        | Op::Mad
        | Op::Max
        | Op::Min
        | Op::Mov
        | Op::Mul
        | Op::Not
        | Op::Or
        | Op::Preex2
        | Op::Presin
        | Op::Quadop
        | Op::Selp
        | Op::Set
        | Op::SetAnd
        | Op::SetOr
        | Op::SetXor
        | Op::Shl
        | Op::Shladd
        | Op::Shr
        | Op::Slct
        | Op::Sub
        | Op::Vote
        | Op::Xor
        | Op::Xmad
            if insn.d_type != DataType::F64 =>
        {
            6
        }
        Op::Rdsv if reads_clock(prog, id) => 6,
        Op::Cvt if converts_predicate(prog, id) => 6,
        Op::Bfind
        | Op::Cos
        | Op::Ex2
        | Op::Lg2
        | Op::Popcnt
        | Op::Quadon
        | Op::Quadpop
        | Op::Rcp
        | Op::Rsq
        | Op::Sin
        | Op::Sqrt => 13,
        _ => 15,
    }
}
