// SPDX-License-Identifier: MIT

//! Makes code of small programs.

use uam_emit::{EmitError, RegAllocError, allocate_registers, emit};
use uam_nv50::{Builder, CondCode, DataFile, DataType, FlowTarget, Op, ProgInfo, Program, ValueId};
use uam_types::Stage;

/// A compute shader with 1024 threads, so with 64 registers.
fn program() -> (Program, Builder) {
    let mut info = ProgInfo::new(Stage::Compute, 3);
    info.compute.num_threads = [32, 32, 1];
    let mut prog = Program::new(info);
    prog.parse_driver_info();
    let bb = prog.new_block();
    prog.func.cfg.insert(bb);
    prog.func.cfg_exit = Some(bb);
    prog.set_entry(bb);
    let mut bld = Builder::default();
    bld.set_block(bb, true);
    (prog, bld)
}

fn exit(prog: &mut Program, bld: &mut Builder) {
    let exit = bld.mk_flow(prog, Op::Exit, FlowTarget::None, CondCode::ALWAYS, None);
    prog[exit].fixed = true;
}

fn load(prog: &mut Program, bld: &mut Builder, address: u32) -> ValueId {
    let value = bld.ssa_gpr(prog);
    let from = bld.mk_symbol(prog, DataFile::MemoryConst, 0, DataType::U32, address);
    bld.mk_load(prog, DataType::U32, value, from, None);
    value
}

fn store(prog: &mut Program, bld: &mut Builder, address: u32, value: ValueId) {
    let to = bld.mk_symbol(prog, DataFile::MemoryShared, 0, DataType::U32, address);
    bld.mk_store(prog, Op::Store, DataType::U32, to, None, value);
}

/// Loads many values before it stores the first one.
fn copy(count: u32) -> Program {
    let (mut prog, mut bld) = program();
    let values: Vec<_> = (0..count)
        .map(|n| load(&mut prog, &mut bld, n * 4))
        .collect();
    for (n, value) in values.into_iter().enumerate() {
        store(&mut prog, &mut bld, n as u32 * 4, value);
    }
    exit(&mut prog, &mut bld);
    prog
}

fn local_accesses(prog: &Program, op: Op) -> usize {
    let insns = prog.blocks().flat_map(|bb| prog.block_insns(bb));
    insns
        .filter(|&insn| prog[insn].op == op && prog.src_file(insn, 0) == DataFile::MemoryLocal)
        .count()
}

#[test]
fn values_that_do_not_fit_move_to_memory() {
    let mut prog = copy(60);
    assert_eq!(allocate_registers(&mut prog), Ok(()));
    assert_eq!((prog.tls_size, prog.max_gpr), (0, 59));

    let mut prog = copy(80);
    assert_eq!(allocate_registers(&mut prog), Ok(()));
    let spilled = local_accesses(&prog, Op::Store);
    assert!(spilled >= 16);
    assert_eq!(local_accesses(&prog, Op::Load), spilled);
    assert_eq!(prog.tls_size as usize, spilled * 4);
    assert!(prog.max_gpr < 64);
    assert!(emit(&mut prog).is_ok());
    assert_eq!(prog.driver.bin.tls_space, prog.tls_size);
}

#[test]
fn not_enough_registers() {
    let (mut prog, mut bld) = program();
    let values: Vec<_> = (0..65).map(|n| load(&mut prog, &mut bld, n * 4)).collect();
    // Values with a fixed register cannot move to memory.
    for (n, &value) in values[..64].iter().enumerate() {
        prog[value].reg.set_id(n as i32);
    }
    for value in values {
        store(&mut prog, &mut bld, 0, value);
    }
    exit(&mut prog, &mut bld);
    assert_eq!(allocate_registers(&mut prog), Err(RegAllocError));
}

#[test]
fn words() {
    let mut prog = copy(1);
    allocate_registers(&mut prog).unwrap();
    let expected = [
        0x001f_bc01_1c20_070f, // control words
        0xef94_0010_0007_ff00, // ldc $r0 c0[0x0]
        0xef5c_0000_0007_ff00, // st s[0x0] $r0
        0xe300_0000_0007_000f, // exit
    ];
    assert_eq!(emit(&mut prog).unwrap(), expected);
}

#[test]
fn global_memory_needs_an_address() {
    let (mut prog, mut bld) = program();
    let value = bld.ssa_gpr(&mut prog);
    let from = bld.mk_symbol(&mut prog, DataFile::MemoryGlobal, 0, DataType::U32, 16);
    bld.mk_load(&mut prog, DataType::U32, value, from, None);
    store(&mut prog, &mut bld, 0, value);
    exit(&mut prog, &mut bld);
    allocate_registers(&mut prog).unwrap();
    assert_eq!(emit(&mut prog), Err(EmitError));
}
