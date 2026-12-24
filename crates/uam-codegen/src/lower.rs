// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

//! Replaces what the hardware does not have, before the program is in SSA form.

mod memory;
mod sysval;
mod texture;

use std::ops::ControlFlow;

use uam_nv50::{
    Builder, CondCode, DataFile, DataType, InsnId, Op, Program, SysVal, ValueId, sub_op,
};
use uam_types::Stage;

use crate::build::Build;

/// The operations of [`Op::Quadop`] for each pixel of a quad.
#[doc(alias = "QUADOP")]
const fn quad_op([q, r, s, t]: [u16; 4]) -> u16 {
    q << 6 | r << 4 | s << 2 | t
}

const QUAD_ADD: u16 = 0;
const QUAD_SUBR: u16 = 1;
const QUAD_SUB: u16 = 2;
const QUAD_MOV2: u16 = 3;

/// The third operand of [`Op::Shfl`] for the four threads of a quad.
const SHFL_BOUND_QUAD: u32 = 0x1c03;

/// Replaces operations that the hardware does not have with others, and system values, textures,
/// images and buffers with what the driver has in its constant buffer.
#[doc(alias = "GM107LoweringPass")]
pub fn legalize_pre_ssa(prog: &mut Program) {
    Lowering {
        prog,
        bld: Builder::default(),
        vertex_address: None,
    }
    .run();
}

#[doc(alias = "NVC0LoweringPass")]
struct Lowering<'p> {
    prog: &'p mut Program,
    bld: Builder,
    /// Where a geometry shader writes the next vertex.
    #[doc(alias = "gpEmitAddress")]
    vertex_address: Option<ValueId>,
}

impl Build for Lowering<'_> {
    fn parts(&mut self) -> (&mut Program, &mut Builder) {
        (self.prog, &mut self.bld)
    }
}

impl Lowering<'_> {
    fn run(&mut self) {
        if self.prog.stage == Stage::Geometry {
            self.start_vertices();
        }
        self.visit_insns(Self::instruction);
    }

    fn start_vertices(&mut self) {
        let Some(entry) = self.prog.func.cfg.root() else {
            return;
        };
        self.bld.set_block(entry, false);
        let address = self.load_imm(0);
        self.vertex_address = Some(address);
        let exit = self.prog.func.cfg_exit.and_then(|bb| self.prog[bb].exit());
        if let Some(exit) = exit {
            self.bld.set_position(self.prog, exit, false);
            self.bld.mk_mov_to_reg(self.prog, 0, address);
        }
    }

    fn instruction(&mut self, insn: InsnId) -> ControlFlow<()> {
        self.bld.set_position(self.prog, insn, false);
        self.check_predicate(insn);
        let mut flow = ControlFlow::Continue(());
        match self.prog[insn].op {
            Op::Pfetch => self.vertex_offset(insn),
            Op::Dfdx => self.derivative(insn, 1, [QUAD_SUB, QUAD_SUBR, QUAD_SUB, QUAD_SUBR]),
            Op::Dfdy => self.derivative(insn, 2, [QUAD_SUB, QUAD_SUB, QUAD_SUBR, QUAD_SUBR]),
            Op::Popcnt => {
                let ty = self.prog[insn].s_type;
                let (a, b) = (self.prog[insn].src(0), self.prog[insn].src(1));
                let masked = self.scratch();
                self.op2(Op::And, ty, masked, a, b);
                self.prog.set_src(insn, 0, masked);
                self.prog.set_src(insn, 1, None);
            }
            Op::Suq => self.image_size(insn),
            Op::Tex | Op::Txb | Op::Txl | Op::Txf | Op::Txg => self.texture(insn),
            Op::Txd => self.texture_grad(insn),
            Op::Txlq => self.texture_lod(insn),
            Op::Txq => self.texture_query(insn),
            Op::Ex2 => {
                let (dst, src) = (self.prog[insn].def(0), self.prog[insn].src(0));
                self.op1(Op::Preex2, DataType::F32, dst, src);
                self.prog.set_src(insn, 0, dst);
            }
            Op::Pow => self.pow(insn),
            Op::Div => self.div(insn),
            Op::Mod => self.modulo(insn),
            Op::Sqrt => self.sqrt(insn),
            Op::Emit | Op::Restart => self.emit_vertex(insn),
            Op::Rdsv => self.read_sysval(insn),
            Op::Pixld => self.pixel_load(insn),
            Op::Export => {
                flow = self.export(insn);
                self.fetch_address(insn);
            }
            Op::Store | Op::Load => {
                self.memory(insn);
                self.fetch_address(insn);
            }
            Op::Vfetch | Op::Linterp | Op::Pinterp => self.fetch_address(insn),
            Op::Atom => self.atomic(insn),
            Op::Sustp | Op::Suldp | Op::Suredp => self.surface(insn),
            Op::Bufq => self.buffer_size(insn),
            _ => {}
        }
        flow
    }

    /// Turns a condition in a register into a predicate.
    #[doc(alias = "checkPredicate")]
    fn check_predicate(&mut self, insn: InsnId) {
        let Some(value) = self.prog[insn].predicate() else {
            return;
        };
        if self.prog[value].in_file(DataFile::Predicate) {
            return;
        }
        let ty = self.prog[insn].d_type;
        let predicate = self.prog.new_lvalue(DataFile::Predicate);
        self.set(CondCode::NEU, [ty; 2], predicate, 0, value);
        let cc = self.prog[insn].cc;
        self.prog.set_predicate(insn, cc, predicate);
    }

    /// Finds the place of a vertex among those of all threads.
    #[doc(alias = "handlePFETCH")]
    fn vertex_offset(&mut self, insn: InsnId) {
        const U32: DataType = DataType::U32;
        let [low, high, vertex] = [self.scratch(), self.scratch(), self.scratch()];
        let info = self.sysval(SysVal::InvocationInfo, 0);
        self.op1(Op::Rdsv, U32, low, info);
        self.op2(Op::Shr, U32, high, low, 16);
        self.op2(Op::And, U32, low, low, 0xff);
        self.op2(Op::And, U32, high, high, 0xff);
        let index = self.prog[insn].src(0);
        if let Some(relative) = self.prog[insn].src(1) {
            self.op2(Op::Add, U32, vertex, index, relative);
        } else {
            self.mov(vertex, index);
        }
        self.op3(Op::Mad, U32, low, low, high, vertex);
        self.prog.set_src(insn, 0, low);
        self.prog.set_src(insn, 1, None);
    }

    /// Subtracts the values of two pixels of a quad.
    #[doc(alias = "handleDFDX")]
    fn derivative(&mut self, insn: InsnId, other: u32, ops: [u16; 4]) {
        let src = self.prog[insn].src(0);
        let value = self.scratch();
        let shuffle = self.op3(Op::Shfl, DataType::F32, value, src, other, SHFL_BOUND_QUAD);
        self.prog[shuffle].sub_op = sub_op::SHFL_BFLY;
        let quad = &mut self.prog[insn];
        quad.op = Op::Quadop;
        quad.sub_op = quad_op(ops);
        quad.lanes = 0;
        self.prog.set_src(insn, 1, src);
        self.prog.set_src(insn, 0, value);
    }

    #[doc(alias = "handleDIV")]
    fn div(&mut self, insn: InsnId) {
        let ty = self.prog[insn].d_type;
        if !ty.is_float() {
            return;
        }
        let inverse = self.bld.ssa(self.prog, ty.size(), DataFile::Gpr);
        let divisor = self.prog[insn].src(1);
        self.op1(Op::Rcp, ty, inverse, divisor);
        self.prog[insn].op = Op::Mul;
        self.prog.set_src(insn, 1, inverse);
    }

    #[doc(alias = "handleMOD")]
    fn modulo(&mut self, insn: InsnId) {
        let ty = self.prog[insn].d_type;
        if !ty.is_float() {
            return;
        }
        let value = self.bld.scratch(self.prog, ty.size(), DataFile::Gpr);
        let (a, b) = (self.prog[insn].src(0), self.prog[insn].src(1));
        self.op1(Op::Rcp, ty, value, b);
        self.op2(Op::Mul, ty, value, a, value);
        self.op1(Op::Trunc, ty, value, value);
        self.op2(Op::Mul, ty, value, b, value);
        self.prog[insn].op = Op::Sub;
        self.prog.set_src(insn, 1, value);
    }

    /// The square root is x / sqrt(x) for 64 bits, or 0 if x is not positive.
    #[doc(alias = "handleSQRT")]
    fn sqrt(&mut self, insn: InsnId) {
        const F64: DataType = DataType::F64;
        if Op::Sqrt.is_supported(self.prog[insn].d_type) {
            return;
        }
        let src = self.prog[insn].src(0);
        let predicate = self.ssa_in(DataFile::Predicate);
        let zero = self.bld.load_imm_f64(self.prog, None, 0.0);
        let dst = self.ssa_wide();
        self.op1(Op::Rsq, F64, dst, src);
        self.set(CondCode::LE, [F64; 2], predicate, src, zero);
        self.op3(Op::Selp, DataType::U64, dst, zero, dst, predicate);
        self.prog[insn].op = Op::Mul;
        self.prog.set_src(insn, 1, dst);
    }

    #[doc(alias = "handlePOW")]
    fn pow(&mut self, insn: InsnId) {
        const F32: DataType = DataType::F32;
        let (base, exponent) = (self.prog[insn].src(0), self.prog[insn].src(1));
        let value = self.scratch();
        self.op1(Op::Lg2, F32, value, base);
        let mul = self.op2(Op::Mul, F32, value, exponent, value);
        self.prog[mul].dnz = true;
        self.op1(Op::Preex2, F32, value, value);
        self.prog[insn].op = Op::Ex2;
        self.prog.set_src(insn, 0, value);
        self.prog.set_src(insn, 1, None);
    }

    /// The results of a fragment shader stay in fixed registers until its end.
    #[doc(alias = "handleEXPORT")]
    fn export(&mut self, insn: InsnId) -> ControlFlow<()> {
        match self.prog.stage {
            Stage::Fragment => {
                if self.prog[insn].src_ref(0).is_indirect(0) {
                    return ControlFlow::Break(());
                }
                let symbol = self.prog[insn].src(0);
                let id = symbol.map_or(0, |symbol| self.prog[symbol].reg.offset() / 4);
                self.prog[insn].op = Op::Mov;
                self.prog[insn].sub_op = sub_op::MOV_FINAL;
                let value = *self.prog[insn].src_ref(1);
                self.prog.set_src_ref(insn, 0, value);
                self.prog.set_src(insn, 1, None);
                let dst = self.prog.new_lvalue(DataFile::Gpr);
                self.prog.set_def(insn, 0, dst);
                self.prog[dst].reg.set_id(id);
                self.prog.max_gpr = self.prog.max_gpr.max(id);
            }
            Stage::Geometry => self.prog.set_indirect(insn, 0, 1, self.vertex_address),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    #[doc(alias = "handleOUT")]
    fn emit_vertex(&mut self, insn: InsnId) {
        let prog = &mut *self.prog;
        let stream = |insn, s| prog.src_immediate(insn, s).map(|stream| stream.u32());
        let emit = prog[insn].prev().filter(|&prev| {
            prog[insn].op == Op::Restart
                && prog[prev].op == Op::Emit
                && stream(insn, 0).is_some()
                && stream(insn, 0) == stream(prev, 1)
        });
        if let Some(emit) = emit {
            prog[emit].sub_op = sub_op::EMIT_RESTART;
            prog.delete_insn(insn);
            return;
        }
        prog.set_def(insn, 0, self.vertex_address);
        prog.set_src(insn, 1, prog[insn].src(0));
        prog.set_src(insn, 0, self.vertex_address);
    }

    /// Inputs and outputs with an index in a register need another form of the address.
    fn fetch_address(&mut self, insn: InsnId) {
        let indexed = match self.prog[insn].op {
            Op::Vfetch | Op::Export => !self.prog[insn].per_patch,
            Op::Linterp | Op::Pinterp => true,
            _ => false,
        };
        let (Some(index), Some(symbol)) = (self.prog[insn].indirect(0, 0), self.prog[insn].src(0))
        else {
            return;
        };
        if !indexed {
            return;
        }
        let base = self.prog.clone_value(symbol);
        let address = self.ssa();
        let fetch = self.op1(Op::Afetch, DataType::U32, address, symbol);
        self.prog.set_indirect(fetch, 0, 0, index);
        self.prog[base].reg.set_offset(0);
        self.prog.set_src(insn, 0, base);
        self.prog.set_indirect(insn, 0, 0, address);
    }
}
