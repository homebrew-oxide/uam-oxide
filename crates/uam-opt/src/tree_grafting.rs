// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Flow, VisitorMut, for_basic_blocks, visit_node_mut};
use uam_ir::{Inst, Ir, LodInfo, NodeId, Rvalue, Uses, VarId, VarMode};

/// Puts the value of a variable that is read once into the place where it is read, if nothing in
/// between changes what the value is made of.
pub fn do_tree_grafting(ir: &mut Ir) -> bool {
    let uses = Uses::of_list(ir, ir.body);
    let mut progress = false;
    for_basic_blocks(ir, ir.body, &mut |ir, first, last| {
        let mut next = Some(first);
        while let Some(node) = next {
            next = ir.next(node).filter(|_| node != last);
            if let Some(var) = graftable(ir, node, &uses) {
                progress |= graft(ir, node, var, last);
            }
        }
    });
    progress
}

fn graftable(ir: &Ir, node: NodeId, uses: &Uses) -> Option<VarId> {
    let Inst::Assign(assign) = &ir[node] else {
        return None;
    };
    let id = assign.whole_variable_written(ir)?;
    let var = &ir[id];
    let has_other_readers = matches!(
        var.data.mode,
        VarMode::FunctionOut
            | VarMode::FunctionInout
            | VarMode::ShaderOut
            | VarMode::ShaderStorage
            | VarMode::ShaderShared
    );
    if has_other_readers || var.data.precise || var.ty.is_sampler() || var.ty.is_image() {
        return None;
    }
    let uses = uses.vars.get(&id)?;
    (uses.declared && uses.assigned == 1 && uses.referenced == 2).then_some(id)
}

#[doc(alias = "try_tree_grafting")]
fn graft(ir: &mut Ir, node: NodeId, var: VarId, last: NodeId) -> bool {
    let mut graft = Graft {
        node,
        var,
        done: false,
    };
    let mut at = node;
    while at != last
        && let Some(next) = ir.next(at)
    {
        at = next;
        if visit_node_mut(&mut graft, ir, at) == Flow::Stop {
            return graft.done;
        }
    }
    false
}

struct Graft {
    node: NodeId,
    var: VarId,
    done: bool,
}

impl Graft {
    /// Whether the value went into this place.
    fn put(&mut self, ir: &mut Ir, value: &mut Rvalue) -> bool {
        if value.as_var() != Some(self.var) {
            return false;
        }
        if let Inst::Assign(assign) = &mut ir[self.node] {
            *value = std::mem::replace(&mut assign.rhs, Rvalue::Error);
        }
        ir.remove(self.node);
        self.done = true;
        true
    }

    fn put_any<'a>(
        &mut self,
        ir: &mut Ir,
        values: impl IntoIterator<Item = &'a mut Rvalue>,
    ) -> Flow {
        if values.into_iter().any(|value| self.put(ir, value)) {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// Stops if the value reads a variable that is written now.
    #[doc(alias = "check_graft")]
    fn is_changed_by(&self, ir: &Ir, var: VarId) -> bool {
        matches!(&ir[self.node], Inst::Assign(assign) if assign.rhs.uses(var))
    }
}

impl VisitorMut for Graft {
    fn enter(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Loop(_) => Flow::Stop,
            Inst::Function(_) => Flow::Skip,
            Inst::If(condition, ..) => {
                if self.put(ir, condition) {
                    Flow::Stop
                } else {
                    Flow::Skip
                }
            }
            Inst::Call(call) => {
                for (i, arg) in call.args.iter_mut().enumerate() {
                    let Some(&parameter) = ir[call.callee].parameters.get(i) else {
                        break;
                    };
                    let stop = if matches!(
                        ir[parameter].data.mode,
                        VarMode::FunctionIn | VarMode::ConstIn
                    ) {
                        self.put(ir, arg)
                    } else {
                        // The original looks for the parameter here and not for the argument.
                        self.is_changed_by(ir, parameter)
                    };
                    if stop {
                        return Flow::Stop;
                    }
                }
                let result = call.return_deref.as_ref();
                match result.and_then(Rvalue::variable_referenced) {
                    Some(var) if self.is_changed_by(ir, var) => Flow::Stop,
                    _ => Flow::Continue,
                }
            }
            _ => Flow::Continue,
        }
    }

    fn leave(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            return Flow::Continue;
        };
        if self.put(ir, &mut assign.rhs)
            || assign.condition.as_mut().is_some_and(|c| self.put(ir, c))
        {
            return Flow::Stop;
        }
        match assign.lhs.variable_referenced() {
            Some(var) if self.is_changed_by(ir, var) => Flow::Stop,
            _ => Flow::Continue,
        }
    }

    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        match value {
            Rvalue::Expr(e) => self.put_any(ir, &mut e.operands),
            Rvalue::Swizzle(s) => self.put_any(ir, [&mut *s.value]),
            Rvalue::Texture(t) => {
                let optional = [
                    &mut t.coordinate,
                    &mut t.projector,
                    &mut t.offset,
                    &mut t.shadow_comparator,
                ];
                let lod = match &mut t.lod_info {
                    LodInfo::None => [None, None],
                    LodInfo::Lod(lod) => [Some(lod), None],
                    LodInfo::Grad(x, y) => [Some(x), Some(y)],
                };
                self.put_any(
                    ir,
                    optional
                        .into_iter()
                        .flatten()
                        .chain(lod.into_iter().flatten()),
                )
            }
            _ => Flow::Continue,
        }
    }
}
