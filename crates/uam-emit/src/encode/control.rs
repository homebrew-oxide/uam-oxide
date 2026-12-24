// SPDX-License-Identifier: MIT
// Copyright 2014 Red Hat Inc.

use uam_nv50::{CondCode, DataFile, Modifier, Op, sub_op};

use super::Encoder;

/// Jumps, barriers and the output of vertices.
impl Encoder<'_> {
    pub fn nop(&mut self) {
        self.op(0x50b0_0000);
    }

    /// Everything that jumps to a place that was set before, or ends the program.
    pub fn jump_without_target(&mut self, high: u32) {
        self.op(high);
        self.condition4(0x00, CondCode::TR);
    }

    pub fn bra(&mut self) {
        let Some(flow) = self.insn.flow().copied() else {
            return;
        };
        self.op(match (flow.indirect, flow.absolute) {
            (true, true) => 0xe200_0000,
            (true, false) => 0xe250_0000,
            (false, true) => 0xe210_0000,
            (false, false) => 0xe240_0000,
        });
        if !flow.indirect {
            self.flag(0x07, flow.all_warp);
        }
        self.flag(0x06, flow.limit);
        self.condition4(0x00, CondCode::TR);
        if self.target_in_constant_buffer(flow.indirect) {
            return;
        }
        let mut target = self.target_position();
        // A jump to a control word is not allowed.
        if target.is_multiple_of(32) {
            target += 8;
        }
        if flow.absolute {
            self.field(0x14, 32, target);
        } else {
            self.field(0x14, 24, target.wrapping_sub(self.behind));
        }
    }

    /// Sets the place that a later instruction jumps to.
    pub fn push_target(&mut self, high: u32) {
        self.op_without_predicate(high);
        if !self.target_in_constant_buffer(false) {
            let target = self.target_position();
            self.field(0x14, 24, target.wrapping_sub(self.behind));
        }
    }

    fn target_position(&self) -> u32 {
        let target = self.insn.flow().and_then(|flow| flow.block());
        target.map_or(0, |bb| self.prog[bb].bin_pos)
    }

    fn target_in_constant_buffer(&mut self, indirect: bool) -> bool {
        let found = self.file(0) == DataFile::MemoryConst;
        if found {
            if indirect {
                self.gpr(0x08, self.indirect(0, 0));
            }
            self.constant(0x24, 0, 0);
            self.flag(0x05, true);
        }
        found
    }

    pub fn out(&mut self) {
        let is_emit = self.insn.op == Op::Emit;
        let is_cut = !is_emit || self.insn.sub_op != 0;
        self.op_with([0xfbe0_0000, 0xebe0_0000, 0xf6e0_0000], 1);
        self.flag(0x27, is_emit);
        self.flag(0x28, is_cut);
        self.src0_and_def();
    }

    pub fn bar(&mut self) {
        let operation = match self.insn.sub_op {
            sub_op::BAR_RED_POPC => 0x02,
            sub_op::BAR_RED_AND => 0x0a,
            sub_op::BAR_RED_OR => 0x12,
            sub_op::BAR_ARRIVE => 0x81,
            _ => 0x80,
        };
        self.op(0xf0a8_0000);
        self.field(0x20, 8, operation);
        if self.file(0) == DataFile::Gpr {
            self.src_gpr(0x08, 0);
        } else {
            self.field(0x08, 8, self.immediate(0));
            self.flag(0x2b, true);
        }
        if self.file(1) == DataFile::Gpr {
            self.src_gpr(0x14, 1);
        } else {
            // The original takes the wrong operand.
            self.field(0x14, 12, self.immediate(0));
            self.flag(0x2c, true);
        }
        if self.insn.src(2).is_some() && self.insn.pred_src != 2 {
            self.src_predicate(0x27, 2);
            self.flag(0x2a, self.mods(2) == Modifier::NOT);
        } else {
            self.predicate(0x27, None);
        }
    }

    pub fn membar(&mut self) {
        self.op(0xef98_0000);
        self.field(0x08, 2, u32::from(self.insn.sub_op) >> 2);
    }

    pub fn vote(&mut self) {
        self.op(0x50d8_0000);
        self.field(0x30, 2, self.insn.sub_op.into());
        let def_in = |file| {
            let mut defs = self.insn.def_values().collect::<Vec<_>>().into_iter().rev();
            defs.find(|&def| self.prog[def].in_file(file))
        };
        let (gpr, predicate) = (def_in(DataFile::Gpr), def_in(DataFile::Predicate));
        self.gpr(0x00, self.joined(gpr));
        self.predicate(0x2d, self.joined(predicate));
        if self.file(0) == DataFile::Predicate {
            self.flag(0x2a, self.mods(0) == Modifier::NOT);
            self.src_predicate(0x27, 0);
        } else {
            self.predicate(0x27, None);
            self.flag(0x2a, self.immediate(0) == 0);
        }
    }
}
