// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller
// Copyright 2014 Red Hat Inc.

use std::fmt;

use uam_nv50::{BlockId, Op, Program};

use crate::encode::encode;
use crate::sched::schedule;

/// The size of an instruction and of a control word in bytes.
const WORD: u32 = 8;
/// A control word is in front of every three instructions.
const BUNDLE: u32 = 4;

/// The program is empty, or there is no code for one of its instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmitError;

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no code for the program")
    }
}

impl std::error::Error for EmitError {}

/// Makes the code of a program after the register allocation and all passes.
///
/// Each block is put behind the one in front of it, without the jump in between. The facts about
/// the code are written to [`Program::driver`].
#[doc(alias = "emitBinary")]
pub fn emit(prog: &mut Program) -> Result<Vec<u64>, EmitError> {
    place_blocks(prog);
    schedule(prog);
    make_room_for_control(prog);

    let mut code = Vec::with_capacity((prog.bin_size / WORD) as usize);
    let mut instructions = 0;
    let mut fp64 = prog.fp64;
    for &bb in &prog.func.order {
        for id in prog.block_insns(bb) {
            let insn = &prog[id];
            push_control(&mut code, insn.sched);
            let behind = (code.len() as u32 + 1) * WORD;
            code.push(encode(prog, id, behind).ok_or(EmitError)?);
            instructions += 1;
            let types = [insn.s_type, insn.d_type];
            fp64 |= types.iter().any(|ty| ty.size() == 8) && types.iter().any(|ty| ty.is_float());
        }
    }

    let info = &mut prog.driver;
    info.io.fp64 |= fp64;
    info.io.fp64_rcprsq = prog.fp64_rcprsq;
    info.io.int_divmod = prog.int_divmod;
    info.bin.max_gpr = prog.max_gpr as i16;
    info.bin.tls_space = prog.tls_size;
    info.bin.code_size = prog.bin_size;
    info.bin.instructions = instructions;
    info.bin.num_syms = 1;
    if code.is_empty() {
        return Err(EmitError);
    }
    Ok(code)
}

/// Adds the control of the next instruction, in a new word if necessary.
fn push_control(code: &mut Vec<u64>, control: u32) {
    let bundle = BUNDLE as usize;
    if code.len().is_multiple_of(bundle) {
        code.push(0);
    }
    let (word, slot) = (code.len() / bundle * bundle, code.len() % bundle - 1);
    code[word] |= u64::from(control & 0x1f_ffff) << (21 * slot);
}

/// Fills the code up to a multiple of 64 bytes, as the hardware reads ahead. The first instruction
/// behind the program jumps to itself.
#[doc(alias = "RetrieveAndPadCode")]
pub fn pad(code: &mut Vec<u64>) {
    const NOP: u64 = 0x50b0_0000_0007_0f00;
    let end = (code.len() + 8) & !7;
    let mut first = true;
    while code.len() < end {
        push_control(code, if first { 0x7ff } else { 0x7e0 });
        let jump = if code.len() % BUNDLE as usize == 1 {
            0xe240_0fff_ff07_000f
        } else {
            0xe240_0fff_ff87_000f
        };
        code.push(if first { jump } else { NOP });
        first = false;
    }
}

/// Decides on the order of the blocks and removes jumps to the block that follows.
#[doc(alias = "prepareEmission")]
fn place_blocks(prog: &mut Program) {
    prog.func.bin_pos = prog.bin_size;
    if let Some(root) = prog.func.cfg.root() {
        prog[root].bin_pos = prog.func.bin_pos;
    }
    prog.func.order.clear();
    for bb in prog.func.cfg.cfg_order() {
        place_block(prog, bb);
    }
}

fn place_block(prog: &mut Program, bb: BlockId) {
    let order = std::mem::take(&mut prog.func.order);
    let mut behind = order.iter().rposition(|&bb| prog[bb].bin_size != 0);
    while let Some(at) = behind {
        let before = order[at];
        behind = at.checked_sub(1);
        if let Some(exit) = prog[before].exit()
            && prog[exit].op == Op::Bra
            && prog[exit].flow().and_then(|flow| flow.block()) == Some(bb)
        {
            prog[before].bin_size -= WORD;
            prog.func.bin_size -= WORD;
            for &later in &order[at + 1..] {
                prog[later].bin_pos -= WORD;
            }
            prog.remove(exit);
            behind = Some(order.len() - 1);
        }
        prog[bb].bin_pos = prog[before].bin_pos + prog[before].bin_size;
        if prog[before].bin_size != 0 {
            break;
        }
    }
    prog.func.order = order;
    prog.func.order.push(bb);

    let mut next = prog[bb].entry();
    while let Some(insn) = next {
        prog[insn].enc_size = WORD as u8;
        prog[bb].bin_size += WORD;
        next = prog[insn].next();
    }
    prog.func.bin_size += prog[bb].bin_size;
}

/// Moves the blocks so that there is room for the control words.
fn make_room_for_control(prog: &mut Program) {
    const BUNDLE_SIZE: u32 = BUNDLE * WORD;
    let mut pos = prog.func.bin_pos;
    for at in 0..prog.func.order.len() {
        let bb = prog.func.order[at];
        let block = &mut prog[bb];
        let left_in_bundle = pos.next_multiple_of(BUNDLE_SIZE) - pos;
        let bundles = block
            .bin_size
            .saturating_sub(left_in_bundle)
            .div_ceil(BUNDLE_SIZE - WORD);
        block.bin_pos = pos;
        block.bin_size += bundles * WORD;
        pos += block.bin_size;
    }
    prog.func.bin_size = pos - prog.func.bin_pos;
    prog.bin_size += prog.func.bin_size;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding() {
        let mut code = vec![0; 8];
        pad(&mut code);
        assert_eq!(code.len(), 16);
        assert_eq!(code[8], 0x7e0 << 42 | 0x7e0 << 21 | 0x7ff);
        assert_eq!(code[9], 0xe240_0fff_ff07_000f);
        let mut code = vec![0; 7];
        pad(&mut code);
        assert_eq!(code[4..], [0x7ff << 42, 0, 0, 0xe240_0fff_ff87_000f]);
    }
}
