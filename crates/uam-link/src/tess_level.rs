// SPDX-License-Identifier: MIT
// Copyright (c) 2013 Intel Corporation

//! Replaces the arrays `gl_TessLevelOuter` and `gl_TessLevelInner` by vectors.

use uam_ir::build::binop;
use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut, visit_node_mut,
};
use uam_ir::{Assign, Call, CloneMap, Inst, Ir, NodeId, Op, Rvalue, VarId, VarMode};
use uam_types::types::intern;
use uam_types::{Stage, Type};

#[doc(alias = "lower_tess_level")]
pub(crate) fn lower(ir: &mut Ir, stage: Stage) {
    if matches!(stage, Stage::TessCtrl | Stage::TessEval) {
        visit_list_mut(&mut Lower::default(), ir, ir.body);
    }
}

#[doc(alias = "lower_tess_level_visitor")]
#[derive(Default)]
struct Lower {
    /// The array and the vector instead of it.
    outer: Option<(VarId, VarId)>,
    inner: Option<(VarId, VarId)>,
}

impl Lower {
    /// The vector instead of a whole array of levels.
    #[doc(alias = "lower_tess_level_array")]
    #[doc(alias = "is_tess_level_array")]
    fn vector(&self, value: &Rvalue) -> Option<VarId> {
        if value.ty().element() != Some(Type::FLOAT) {
            return None;
        }
        let var = value.variable_referenced()?;
        let pairs = [self.outer, self.inner].into_iter().flatten();
        { pairs }.find_map(|(old, new)| (old == var).then_some(new))
    }

    /// Turns an assignment to an extracted component into one to the whole vector.
    fn fix_lhs(ir: &Ir, assign: &mut Assign) {
        let Rvalue::Expr(extract) = &mut assign.lhs else {
            return;
        };
        let Some(index) = extract.operands.pop() else {
            return;
        };
        let Some(vector) = extract.operands.pop() else {
            return;
        };
        let ty = vector.ty();
        if let Some(index) = index.evaluate(ir) {
            assign.write_mask = 1u32.wrapping_shl(index.u32(0)) & 0xf;
        } else {
            let value = std::mem::replace(&mut assign.rhs, Rvalue::Error);
            assign.rhs = Rvalue::expr(Op::VectorInsert, ty, vec![vector.clone(), value, index]);
            assign.write_mask = (1 << ty.vector_elements) - 1;
        }
        assign.lhs = vector;
    }

    /// Splits an assignment of the whole array behind `vector`. The new assignments stand in front
    /// of `node`.
    fn split(&mut self, ir: &mut Ir, node: NodeId, assign: &Assign, vector: VarId) {
        for i in 0..ir[vector].ty.vector_elements {
            let element = |value: &Rvalue| Rvalue::index(value.clone(), i as i32);
            let mut rhs = element(&assign.rhs);
            self.replace(ir, &mut rhs, At::read(node));
            let mut assign = Assign::new(element(&assign.lhs), rhs, None);
            self.replace(ir, &mut assign.lhs, At::read(node));
            Self::fix_lhs(ir, &mut assign);
            let assign = ir.new_node(Inst::Assign(assign));
            ir.insert_before(node, assign);
        }
        ir.remove(node);
    }

    /// Gives a call a copy of the levels, because they are no array any more.
    fn copy_arguments(&mut self, ir: &mut Ir, node: NodeId, call: &mut Call) {
        for (i, arg) in call.args.iter_mut().enumerate() {
            let Some(&formal) = ir[call.callee].parameters.get(i) else {
                break;
            };
            if self.vector(arg).is_none() {
                continue;
            }
            let copy = ir.new_var(arg.ty(), "", VarMode::Temporary);
            let copy_node = ir.new_node(Inst::Variable(copy));
            ir.insert_before(node, copy_node);
            let copy = ir.deref(copy);
            let levels = std::mem::replace(arg, copy.into());
            let mode = ir[formal].data.mode;
            if matches!(mode, VarMode::FunctionIn | VarMode::FunctionInout) {
                let assign = Assign::new(copy, levels.clone(), None);
                let assign = ir.new_node(Inst::Assign(assign));
                ir.insert_before(node, assign);
                visit_node_mut(self, ir, assign);
            }
            if matches!(mode, VarMode::FunctionOut | VarMode::FunctionInout) {
                let assign = ir.new_node(Inst::Assign(Assign::new(levels, copy, None)));
                ir.insert_after(node, assign);
                visit_node_mut(self, ir, assign);
            }
        }
    }
}

impl VisitorMut for Lower {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Index(index) = value
            && let Some(vector) = self.vector(&index.array)
        {
            let index = std::mem::replace(&mut *index.index, Rvalue::Error);
            *value = binop(Op::VectorExtract, ir.deref(vector), index);
        }
    }

    fn variable(&mut self, ir: &mut Ir, var: VarId) -> Flow {
        let (pair, name, ty) = match ir[var].name() {
            "gl_TessLevelOuter" => (&mut self.outer, "gl_TessLevelOuterMESA", Type::VEC4),
            "gl_TessLevelInner" => (&mut self.inner, "gl_TessLevelInnerMESA", Type::VEC2),
            _ => return Flow::Continue,
        };
        if pair.is_none()
            && let Some(node) = ir[var].node
        {
            let vector = ir.clone_var(var, &mut CloneMap::default());
            ir[vector].given_name = Some(intern(name));
            ir[vector].ty = ty;
            ir[vector].data.max_array_access = 0;
            let vector_node = ir.new_node(Inst::Variable(vector));
            ir.replace_with(node, vector_node);
            *pair = Some((var, vector));
        }
        Flow::Continue
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Call(call) = inst {
            self.copy_arguments(ir, node, call);
        }
        replace_in_inst(self, ir, node, inst);
        if let Inst::Assign(assign) = inst {
            let vector = self.vector(&assign.lhs);
            if let Some(vector) = vector.or_else(|| self.vector(&assign.rhs)) {
                self.split(ir, node, assign, vector);
            } else {
                self.replace(ir, &mut assign.lhs, At::read(node));
                Self::fix_lhs(ir, assign);
            }
        }
        Flow::Continue
    }
}
