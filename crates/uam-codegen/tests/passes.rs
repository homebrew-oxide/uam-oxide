// SPDX-License-Identifier: MIT

//! Runs passes on small programs.

use uam_codegen::{SSA_STEPS, from_tgsi};
use uam_nv50::{Builder, DataFile, DataType, InsnId, Op, ProgInfo, Program, ValueId};
use uam_tgsi::{File, Instruction, Opcode, Src, Token};
use uam_types::Stage;

fn program() -> (Program, Builder) {
    let mut prog = Program::new(ProgInfo::new(Stage::Compute, 3));
    let bb = prog.new_block();
    prog.func.cfg.insert(bb);
    prog.func.cfg_exit = Some(bb);
    prog.set_entry(bb);
    let mut bld = Builder::default();
    bld.set_block(bb, true);
    (prog, bld)
}

fn run(prog: &mut Program, name: &str) {
    let step = SSA_STEPS.iter().find(|step| step.name == name);
    (step.expect("there is such a pass").run)(prog);
}

fn store(prog: &mut Program, bld: &mut Builder, value: ValueId) {
    let to = bld.mk_symbol(prog, DataFile::MemoryShared, 0, DataType::U32, 0);
    bld.mk_store(prog, Op::Store, DataType::U32, to, None, value);
}

fn insns(prog: &Program, op: Op) -> Vec<InsnId> {
    let insns = prog.blocks().flat_map(|bb| prog.block_insns(bb));
    insns.filter(|&insn| prog[insn].op == op).collect()
}

/// Loads four words of which the third one is not used.
fn split_load(file: DataFile) -> (Program, ValueId) {
    let (mut prog, mut bld) = program();
    let address = bld.ssa(&mut prog, 8, DataFile::Gpr);
    let from = bld.mk_symbol(&mut prog, DataFile::MemoryConst, 0, DataType::U64, 0);
    bld.mk_load(&mut prog, DataType::U64, address, from, None);
    let words: [_; 4] = std::array::from_fn(|_| bld.ssa_gpr(&mut prog));
    let from = bld.mk_symbol(&mut prog, file, 0, DataType::B128, 16);
    let load = bld.mk_load(&mut prog, DataType::B128, words[0], from, address);
    for (d, &word) in words.iter().enumerate().skip(1) {
        prog.set_def(load, d, word);
    }
    for d in [0, 1, 3] {
        store(&mut prog, &mut bld, words[d]);
    }
    run(&mut prog, "DeadCodeElim");
    (prog, address)
}

#[test]
fn address_of_a_split_load() {
    let (prog, address) = split_load(DataFile::MemoryGlobal);
    let loads = insns(&prog, Op::Load);
    assert_eq!(loads.len(), 3);
    for (load, offset) in [(loads[1], 16), (loads[2], 28)] {
        let symbol = prog[load].src(0).unwrap();
        assert_eq!(prog[symbol].reg.offset(), offset);
        assert_eq!(prog[load].indirect(0, 0), Some(address));
    }
    // The code of the original has the wrong address here.
    let (prog, _) = split_load(DataFile::MemoryLocal);
    let loads = insns(&prog, Op::Load);
    assert_eq!(prog[loads[2]].indirect(0, 0), None);
}

#[test]
fn nan_of_an_addend() {
    for (a, c, sum) in [
        (0xffff_ffff, 0x7fc0_1234, 0x7fc0_1234),
        (0x7fc0_0001, 0xff80_0001, 0xffc0_0001),
        (0xffc0_4321, 0x3f80_0000, 0xffc0_4321),
    ] {
        let (mut prog, mut bld) = program();
        let [a, b, c] = [a, 0x4000_0000, c].map(|bits| {
            let (value, imm) = (bld.ssa_gpr(&mut prog), bld.mk_imm(&mut prog, bits));
            bld.mk_mov(&mut prog, value, imm, DataType::U32);
            value
        });
        let result = bld.ssa_gpr(&mut prog);
        let mad = bld.mk_op3(&mut prog, Op::Mad, DataType::F32, result, a, b, c);
        store(&mut prog, &mut bld, result);
        run(&mut prog, "ConstantFolding");
        assert_eq!(prog[mad].op, Op::Mov);
        assert_eq!(prog[prog[mad].src(0).unwrap()].reg.u32(), sum);
    }
}

fn convert(opcodes: &[Opcode]) -> Result<Program, uam_codegen::Error> {
    let tokens = opcodes.iter().map(|&opcode| {
        let mut insn = Instruction::new(opcode);
        if opcode == Opcode::Uif {
            insn.src.push(Src {
                file: File::Temporary,
                ..Src::default()
            });
        }
        Token::Instruction(insn)
    });
    let tgsi = uam_tgsi::Program {
        stage: Stage::Compute,
        tokens: tokens.collect(),
    };
    from_tgsi(&tgsi, ProgInfo::new(Stage::Compute, 3))
}

#[test]
fn incomplete_blocks() {
    use Opcode::{Bgnloop, Brk, Cont, Else, End, Endif, Endloop, Uif};
    for opcodes in [
        &[][..],
        &[Endif, End],
        &[Else, Endif, End],
        &[Endloop, End],
        &[Brk, End],
        &[Cont, End],
        &[Uif, Endloop, End],
        &[Bgnloop, Endif, End],
    ] {
        assert!(convert(opcodes).is_err(), "{opcodes:?}");
    }
    assert!(convert(&[Bgnloop, Brk, Endloop, End]).is_ok());
}
