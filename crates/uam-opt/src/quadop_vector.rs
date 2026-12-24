// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::Emitter;
use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Constant, Ir, Op, Rvalue};
use uam_types::Type;

/// Builds vectors with an assignment for the constant components and one for each other component.
pub fn lower_quadop_vector(ir: &mut Ir) -> bool {
    let mut v = LowerVector { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct LowerVector {
    progress: bool,
}

impl VisitorMut for LowerVector {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        if e.op != Op::Vector {
            return;
        }
        let mut to = Emitter::before(ir, at.node);
        let temp = to.temp(e.ty);
        let mut constants = [0; 16];
        let mut count = 0;
        let mut write_mask = 0;
        for (i, operand) in e.operands.iter().enumerate() {
            if let Some(constant) = operand.as_constant() {
                // The original leaves 64-bit numbers out, so they become zero.
                constants[count] = if e.ty.is_64bit() {
                    0
                } else {
                    constant.values[0]
                };
                count += 1;
                write_mask |= 1 << i;
            }
        }
        if count > 0 {
            let ty = Type::instance(e.ty.base, count as u32, 1, 0, false);
            to.set_masked(temp, Constant::new(ty, constants), write_mask);
        }
        for (i, operand) in std::mem::take(&mut e.operands).into_iter().enumerate() {
            if operand.as_constant().is_none() {
                to.set_masked(temp, operand, 1 << i);
            }
        }
        *value = temp.into();
        self.progress = true;
    }
}

/// `noise` gives zero.
pub fn lower_noise(ir: &mut Ir) -> bool {
    let mut v = LowerNoise { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct LowerNoise {
    progress: bool,
}

impl VisitorMut for LowerNoise {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        if value.as_expr().is_some_and(|e| e.op == Op::Noise) {
            *value = Constant::zero(value.ty()).into();
            self.progress = true;
        }
    }
}
