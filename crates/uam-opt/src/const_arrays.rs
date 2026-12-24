// SPDX-License-Identifier: MIT
// Copyright (C) 2014 Intel Corporation

use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_value, visit_list_mut};
use uam_ir::{Declared, Inst, Ir, Rvalue, VarMode};
use uam_types::Stage;

/// Makes uniforms of constant arrays, so that the shader does not have to fill a temporary array.
pub fn lower_const_arrays_to_uniforms(ir: &mut Ir, stage: Stage) -> bool {
    let mut v = ConstArrays { stage, count: 0 };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.count > 0
}

struct ConstArrays {
    stage: Stage,
    count: u32,
}

impl VisitorMut for ConstArrays {
    const REPLACE: Replace = Replace::Leave;

    fn enter_value(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        if let Rvalue::Texture(_) = value {
            return Flow::Skip;
        }
        Flow::Continue
    }

    fn leave_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        replace_in_value(self, ir, value, at);
        Flow::Continue
    }

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        let Some(constant) = value.as_constant().filter(|c| c.ty.is_array()) else {
            return;
        };
        let constant = constant.clone();
        let name = format!("constarray_{:x}_{}", self.count, self.stage as u32);
        self.count += 1;
        let uniform = ir.new_var(constant.ty, &name, VarMode::Uniform);
        let var = &mut ir[uniform];
        var.constant_initializer = Some(constant.clone());
        var.data.has_initializer = true;
        var.data.how_declared = Declared::Hidden;
        var.data.read_only = true;
        var.data.max_array_access = constant.ty.length as i32 - 1;
        var.constant_value = Some(constant);
        let declaration = ir.new_node(Inst::Variable(uniform));
        ir.push_head(ir.body, declaration);
        *value = ir.deref(uniform).into();
    }
}
