// SPDX-License-Identifier: MIT
// Copyright (C) 2013 Intel Corporation

use uam_ir::build::{Emitter, equal};
use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Constant, Inst, Ir, Op, Rvalue};

/// Writes one component of a vector with an assignment. If the number of the component is not
/// known, there is one for each component with a comparison.
pub fn lower_vector_insert(ir: &mut Ir, lower_nonconstant_index: bool) -> bool {
    let mut v = VectorInsert {
        lower_nonconstant_index,
        progress: false,
    };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct VectorInsert {
    lower_nonconstant_index: bool,
    progress: bool,
}

impl VisitorMut for VectorInsert {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        if e.op != Op::VectorInsert {
            return;
        }
        let constant = e.operands[2].evaluate(ir);
        if constant.is_none() && !self.lower_nonconstant_index {
            return;
        }
        let mut operands = std::mem::take(&mut e.operands).into_iter();
        let (Some(vector), Some(component), Some(index)) =
            (operands.next(), operands.next(), operands.next())
        else {
            return;
        };
        let mut to = Emitter::before(ir, at.node);
        let temp = to.temp(vector.ty());
        if let Some(constant) = constant {
            to.set(temp, vector);
            to.set_masked(temp, component, 1u32.wrapping_shl(constant.u32(0)) & 0xf);
        } else {
            let source = to.temp(component.ty());
            to.set(temp, vector);
            to.set(source, component);
            for i in 0..u32::from(e.ty.vector_elements) {
                let mut number = Constant::zero(index.ty());
                number.set_u32(0, i);
                let condition = to.temp(uam_types::Type::BOOL);
                let copy = to.ir.copy_value(&index);
                to.set(condition, equal(copy, number));
                let (then, otherwise) = (to.ir.new_list(), to.ir.new_list());
                Emitter::end(to.ir, then).set_masked(temp, source, 1 << i);
                to.emit(Inst::If(condition.into(), then, otherwise));
            }
        }
        *value = temp.into();
        self.progress = true;
    }
}
