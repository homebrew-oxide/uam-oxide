// SPDX-License-Identifier: MIT
// Copyright (C) 2010, 2013 Intel Corporation

//! Passes for components of vectors whose number is only known when the shader runs.

use uam_ir::build::{Emitter, binop, equal};
use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut};
use uam_ir::{Assign, Constant, Deref, Expr, Inst, Ir, NodeId, Op, Rvalue, VarMode};
use uam_types::Stage;

/// Compares an index with up to four numbers behind each other.
pub(crate) fn compare_index_block(
    to: &mut Emitter<'_>,
    index: Deref,
    base: u32,
    components: u32,
) -> Deref {
    let index = if components > 1 {
        Rvalue::swizzle(index, [0; 4], components)
    } else {
        index.into()
    };
    let mut numbers = [0; 16];
    for (i, number) in (base..base + 4).zip(&mut numbers) {
        *number = i.into();
    }
    let numbers = Constant::new(index.ty(), numbers);
    let comparison = equal(index, numbers);
    let result = to.temp(comparison.ty());
    to.set(result, comparison);
    result
}

/// Reads a component of a vector with an assignment for each component that has a condition.
pub fn do_vec_index_to_cond_assign(ir: &mut Ir) -> bool {
    let mut v = IndexToCondAssign { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct IndexToCondAssign {
    progress: bool,
}

impl IndexToCondAssign {
    #[doc(alias = "convert_vector_extract_to_cond_assign")]
    fn convert(&mut self, ir: &mut Ir, node: NodeId, value: &mut Rvalue) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        let ty = e.ty;
        let (vector, index) = match e.op {
            Op::VectorExtract => {
                let [vector, index] = take_operands(e);
                (vector, index)
            }
            Op::InterpolateAtCentroid | Op::InterpolateAtOffset | Op::InterpolateAtSample => {
                let Rvalue::Expr(inner) = &mut e.operands[0] else {
                    return;
                };
                if inner.op != Op::VectorExtract {
                    return;
                }
                let [vector, index] = take_operands(inner);
                let ty = vector.ty();
                let mut operands = std::mem::take(&mut e.operands);
                operands[0] = vector;
                (Rvalue::expr(e.op, ty, operands), index)
            }
            _ => return,
        };
        let count = u32::from(vector.ty().vector_elements);
        let mut to = Emitter::before(ir, node);
        let index_temp = to.temp(index.ty());
        to.set(index_temp, index);
        let vector_temp = to.temp(vector.ty());
        to.set(vector_temp, vector);
        let result = to.temp(ty);
        let conditions = compare_index_block(&mut to, index_temp, 0, count);
        let write_mask = (1 << ty.vector_elements) - 1;
        for i in 0..count as u8 {
            let component = |vector: Deref| Rvalue::swizzle(vector, [i, 0, 0, 0], 1);
            let condition = Some(component(conditions));
            let assign = Assign::with_mask(result, component(vector_temp), condition, write_mask);
            to.emit(Inst::Assign(assign));
        }
        *value = result.into();
        self.progress = true;
    }
}

fn take_operands(e: &mut Expr) -> [Rvalue; 2] {
    [0, 1].map(|i| std::mem::replace(&mut e.operands[i], Rvalue::Error))
}

impl VisitorMut for IndexToCondAssign {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) -> Flow {
        match value {
            Rvalue::Expr(e) => {
                for operand in &mut e.operands {
                    self.convert(ir, at.node, operand);
                }
            }
            Rvalue::Swizzle(s) => self.convert(ir, at.node, &mut s.value),
            _ => {}
        }
        Flow::Continue
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Call(call) => {
                for arg in &mut call.args {
                    self.convert(ir, node, arg);
                }
            }
            Inst::Return(Some(value)) | Inst::If(value, ..) => self.convert(ir, node, value),
            _ => {}
        }
        Flow::Continue
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Assign(assign) = inst {
            self.convert(ir, node, &mut assign.rhs);
            if let Some(condition) = &mut assign.condition {
                self.convert(ir, node, condition);
            }
        }
        Flow::Continue
    }
}

/// Makes operations of components of vectors that are read or written with an index.
pub fn lower_vector_derefs(ir: &mut Ir, stage: Stage) {
    let body = ir.body;
    visit_list_mut(&mut VectorDerefs { stage }, ir, body);
}

struct VectorDerefs {
    stage: Stage,
}

impl VectorDerefs {
    fn lower_assign(&self, ir: &mut Ir, node: NodeId, assign: &mut Assign) {
        match &assign.lhs {
            Rvalue::Index(i) if i.array.ty().is_vector() => {}
            _ => return,
        }
        let Rvalue::Index(lhs) = std::mem::replace(&mut assign.lhs, Rvalue::Error) else {
            return;
        };
        let (vector, index) = (*lhs.array, *lhs.index);
        let is_swizzle = matches!(vector, Rvalue::Swizzle(_));
        let count = u32::from(vector.ty().vector_elements);
        if let Some(constant) = index.evaluate(ir) {
            let component = constant.to_u32(0);
            if is_swizzle {
                let component = [(component & 3) as u8, 0, 0, 0];
                assign.set_lhs(Rvalue::swizzle(vector, component, 1));
            } else {
                assign.set_lhs(vector);
                assign.write_mask = 1u32.wrapping_shl(component) & 0xf;
            }
            return;
        }
        let is_shared_output = self.stage == Stage::TessCtrl
            && vector
                .variable_referenced()
                .is_some_and(|var| ir[var].data.mode == VarMode::ShaderOut);
        if !is_shared_output {
            let rhs = std::mem::replace(&mut assign.rhs, Rvalue::Error);
            let operands = vec![ir.copy_value(&vector), rhs, index];
            assign.rhs = Rvalue::expr(Op::VectorInsert, vector.ty(), operands);
            assign.write_mask = (1 << count) - 1;
            assign.set_lhs(vector);
            return;
        }
        // Other invocations write the other components at the same time, so only this one may
        // be written.
        let source = Emitter::before(ir, node).temp(assign.rhs.ty());
        assign.set_lhs(source.into());
        let list = ir.new_list();
        let mut to = Emitter::end(ir, list);
        let index_temp = to.temp(index.ty());
        to.set(index_temp, index);
        for i in 0..count {
            let mut number = Constant::zero(index_temp.ty);
            number.set_u32(0, i);
            let condition = Some(equal(index_temp, number));
            let lhs = to.ir.copy_value(&vector);
            to.emit(Inst::Assign(if is_swizzle {
                let lhs = Rvalue::swizzle(lhs, [i as u8, 0, 0, 0], 1);
                Assign::new(lhs, source, condition)
            } else {
                Assign::with_mask(lhs, source, condition, 1 << i)
            }));
        }
        for added in ir.nodes(list).into_iter().rev() {
            ir.remove(added);
            ir.insert_after(node, added);
        }
    }
}

impl VisitorMut for VectorDerefs {
    const REPLACE: Replace = Replace::Enter;

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        if let Rvalue::Index(i) = value
            && i.array.ty().is_vector()
        {
            let [vector, index] =
                [&mut i.array, &mut i.index].map(|v| std::mem::replace(&mut **v, Rvalue::Error));
            *value = binop(Op::VectorExtract, vector, index);
        }
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Assign(assign) = inst {
            self.lower_assign(ir, node, assign);
        }
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }
}
