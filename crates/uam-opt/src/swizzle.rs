// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Ir, Op, Rvalue};

/// Makes one swizzle of several and removes the ones that change nothing.
pub fn optimize_swizzles(ir: &mut Ir) -> bool {
    let mut v = OptimizeSwizzles { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct OptimizeSwizzles {
    progress: bool,
}

impl VisitorMut for OptimizeSwizzles {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        let Rvalue::Swizzle(outer) = value else {
            return;
        };
        while let Rvalue::Swizzle(inner) = &mut *outer.value {
            for component in &mut outer.mask.components[..usize::from(outer.mask.count)] {
                let inner = inner.mask.used().get(usize::from(*component));
                *component = inner.copied().unwrap_or(0);
            }
            let innermost = std::mem::replace(&mut *inner.value, Rvalue::Error);
            *outer.value = innermost;
            self.progress = true;
        }
        let ty = outer.value.ty();
        let elements = usize::from(ty.vector_elements).max(1);
        if outer.ty == ty && outer.mask.components[..elements] == [0, 1, 2, 3][..elements] {
            *value = std::mem::replace(&mut *outer.value, Rvalue::Error);
            self.progress = true;
        }
    }
}

/// Makes a swizzle of a component of a vector if its number is known.
pub fn do_vec_index_to_swizzle(ir: &mut Ir) -> bool {
    let mut v = IndexToSwizzle { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct IndexToSwizzle {
    progress: bool,
}

impl VisitorMut for IndexToSwizzle {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Expr(e) = value
            && e.op == Op::VectorExtract
            && let Some(index) = e.operands[1].evaluate(ir)
        {
            let vector = std::mem::replace(&mut e.operands[0], Rvalue::Error);
            let last = i32::from(vector.ty().vector_elements) - 1;
            let index = index.i32(0).min(last).max(0) as u8;
            *value = Rvalue::swizzle(vector, [index, 0, 0, 0], 1);
            self.progress = true;
        }
    }
}
