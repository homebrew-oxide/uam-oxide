// SPDX-License-Identifier: MIT
// Copyright (C) 2011 Intel Corporation

use uam_ir::build::{Emitter, add, binop, bit_and, rshift, u2i};
use uam_ir::visit::{
    At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut, visit_node_mut,
};
use uam_ir::{Assign, CloneMap, Inst, Ir, NodeId, Op, Rvalue, VarId, VarMode};
use uam_types::slots::varying_slot::CLIP_DIST0;
use uam_types::{Type, types::intern};

/// Puts the clip distances and behind them the cull distances into one array of vectors, as the
/// target has them.
pub fn lower_clip_cull_distance(ir: &mut Ir) -> bool {
    let clip_size = array_size(ir, "gl_ClipDistance");
    let cull_size = array_size(ir, "gl_CullDistance");
    if clip_size == 0 && cull_size == 0 {
        return false;
    }
    let size = clip_size + cull_size;
    let mut new = [None; 2];
    lower_distance(ir, "gl_ClipDistance", size, 0, &mut new);
    lower_distance(ir, "gl_CullDistance", size, clip_size, &mut new)
}

/// The outputs have the first place in arrays with two elements.
fn direction(mode: VarMode) -> Option<usize> {
    match mode {
        VarMode::ShaderOut => Some(0),
        VarMode::ShaderIn => Some(1),
        _ => None,
    }
}

/// How many distances there are, the larger one of the numbers for inputs and outputs.
#[doc(alias = "lower_distance_visitor_counter")]
fn array_size(ir: &Ir, name: &str) -> u32 {
    let mut sizes = [0; 2];
    for node in ir.iter(ir.body) {
        if let Inst::Variable(var) = ir[node]
            && ir[var].name() == name
            && let Some(direction) = direction(ir[var].data.mode)
            && sizes[direction] == 0
            && let Some(element) = ir[var].ty.element()
        {
            // Inputs of some stages have an array for each vertex.
            let array = if element.is_array() {
                element
            } else {
                ir[var].ty
            };
            sizes[direction] = array.length;
        }
    }
    sizes[0].max(sizes[1])
}

/// Lowers one of the arrays. `offset` is the number of its first component in the new variable.
#[doc(alias = "lower_distance_visitor")]
fn lower_distance(
    ir: &mut Ir,
    name: &str,
    total_size: u32,
    offset: u32,
    new: &mut [Option<VarId>; 2],
) -> bool {
    let mut old = [None; 2];
    let body = ir.body;
    for node in ir.nodes(body) {
        let Inst::Variable(var) = ir[node] else {
            continue;
        };
        if ir[var].name() != name {
            continue;
        }
        let Some(direction) = direction(ir[var].data.mode).filter(|&d| old[d].is_none()) else {
            continue;
        };
        old[direction] = Some(var);
        if new[direction].is_some() {
            ir.remove(node);
            continue;
        }
        let vectors = Type::array_instance(Type::VEC4, total_size.div_ceil(4), 0);
        let combined = ir.clone_var(var, &mut CloneMap::default());
        let is_nested = ir[var].ty.element().is_some_and(Type::is_array);
        let length = ir[var].ty.length;
        let var = &mut ir[combined];
        var.given_name = Some(intern("gl_ClipDistanceMESA"));
        var.data.location = CLIP_DIST0;
        if is_nested {
            var.ty = Type::array_instance(vectors, length, 0);
        } else {
            var.data.max_array_access = vectors.length as i32 - 1;
            var.ty = vectors;
        }
        new[direction] = Some(combined);
        let declaration = ir.new_node(Inst::Variable(combined));
        ir.replace_with(node, declaration);
    }
    if old == [None; 2] {
        return false;
    }
    let mut v = LowerDistance {
        old,
        new: *new,
        offset: offset as i32,
    };
    visit_list_mut(&mut v, ir, body);
    true
}

struct LowerDistance {
    old: [Option<VarId>; 2],
    new: [Option<VarId>; 2],
    offset: i32,
}

impl LowerDistance {
    /// The new variable for an array of distances.
    #[doc(alias = "is_distance_vec8")]
    fn new_variable(&self, value: &Rvalue) -> Option<VarId> {
        if value.ty().element() != Some(Type::FLOAT) {
            return None;
        }
        let var = value.variable_referenced()?;
        let direction = self.old.iter().position(|&old| old == Some(var))?;
        self.new[direction]
    }

    /// The array of vectors for an array of distances.
    #[doc(alias = "lower_distance_vec8")]
    fn lower_array(&self, ir: &Ir, value: &Rvalue) -> Option<Rvalue> {
        let new = ir.deref(self.new_variable(value)?);
        Some(match value {
            Rvalue::Index(i) => Rvalue::index(new, (*i.index).clone()),
            _ => new.into(),
        })
    }

    /// The number of the vector and the number of the component.
    #[doc(alias = "create_indices")]
    fn indices(&self, ir: &mut Ir, node: NodeId, index: Rvalue) -> (Rvalue, Rvalue) {
        let index = if index.ty() == Type::INT {
            index
        } else {
            u2i(index)
        };
        if let Some(index) = index.evaluate(ir) {
            let index = index.i32(0).wrapping_add(self.offset);
            return ((index / 4).into(), (index % 4).into());
        }
        let index = Emitter::before(ir, node).temp_with(index);
        (
            rshift(add(index, self.offset), 2),
            bit_and(add(index, self.offset), 3),
        )
    }

    /// Writes a whole vector in the place of one component.
    fn fix_lhs(ir: &Ir, assign: &mut Assign) {
        let Rvalue::Expr(e) = &mut assign.lhs else {
            return;
        };
        let [vector, index] = [0, 1].map(|i| std::mem::replace(&mut e.operands[i], Rvalue::Error));
        let rhs = std::mem::replace(&mut assign.rhs, Rvalue::Error);
        let operands = vec![ir.copy_value(&vector), rhs, index];
        assign.rhs = Rvalue::expr(Op::VectorInsert, Type::VEC4, operands);
        assign.set_lhs(vector);
        assign.write_mask = 0xf;
    }

    fn visit_new_assignment(&mut self, ir: &mut Ir, node: NodeId) {
        visit_node_mut(self, ir, node);
    }

    fn lower_assign(&mut self, ir: &mut Ir, node: NodeId, assign: &mut Assign) {
        let is_array =
            self.new_variable(&assign.lhs).is_some() || self.new_variable(&assign.rhs).is_some();
        if !is_array {
            self.replace(ir, &mut assign.lhs, At::read(node));
            Self::fix_lhs(ir, assign);
            return;
        }
        for i in 0..assign.lhs.ty().length as i32 {
            let lhs = Rvalue::index(ir.copy_value(&assign.lhs), i);
            let mut rhs = Rvalue::index(ir.copy_value(&assign.rhs), i);
            self.replace(ir, &mut rhs, At::read(node));
            let mut element = Assign::new(lhs, rhs, None);
            self.replace(ir, &mut element.lhs, At::read(node));
            Self::fix_lhs(ir, &mut element);
            let element = ir.new_node(Inst::Assign(element));
            ir.insert_before(node, element);
        }
        ir.remove(node);
    }
}

impl VisitorMut for LowerDistance {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Index(i) = value else {
            return;
        };
        let Some(array) = self.lower_array(ir, &i.array) else {
            return;
        };
        let index = std::mem::replace(&mut *i.index, Rvalue::Error);
        let (vector, component) = self.indices(ir, at.node, index);
        *value = binop(Op::VectorExtract, Rvalue::index(array, vector), component);
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Assign(assign) => {
                self.replace(ir, &mut assign.rhs, At::read(node));
                if let Some(condition) = &mut assign.condition {
                    self.replace(ir, condition, At::read(node));
                }
                self.lower_assign(ir, node, assign);
                return Flow::Continue;
            }
            Inst::Call(call) => {
                let parameters = ir[call.callee].parameters.clone();
                for (parameter, arg) in parameters.into_iter().zip(&mut call.args) {
                    if self.new_variable(arg).is_none() {
                        continue;
                    }
                    let mode = ir[parameter].data.mode;
                    let temp = Emitter::before(ir, node).temp(arg.ty());
                    let distances = std::mem::replace(arg, temp.into());
                    if matches!(mode, VarMode::FunctionIn | VarMode::FunctionInout) {
                        let copy = Assign::new(temp, ir.copy_value(&distances), None);
                        let copy = Emitter::before(ir, node).emit(Inst::Assign(copy));
                        self.visit_new_assignment(ir, copy);
                    }
                    if matches!(mode, VarMode::FunctionOut | VarMode::FunctionInout) {
                        let copy = Assign::new(distances, temp, None);
                        let copy = ir.new_node(Inst::Assign(copy));
                        ir.insert_after(node, copy);
                        self.visit_new_assignment(ir, copy);
                    }
                }
            }
            _ => {}
        }
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }
}
