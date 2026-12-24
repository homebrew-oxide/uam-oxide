// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::visit::{At, Flow, Visitor, for_basic_blocks, visit_node};
use uam_ir::{Inst, Ir, List, NodeId, Rvalue, SigId, Uses, VarId, VarMode};
use uam_types::Packing;

/// Removes variables that nothing reads, with the assignments to them. Uniforms stay if they have
/// a location already.
pub fn do_dead_code(ir: &mut Ir, uniform_locations_assigned: bool) -> bool {
    dead_code(ir, ir.body, uniform_locations_assigned)
}

/// Like [`do_dead_code`] for the variables in each function. Another shader of the program may use
/// the global ones.
pub fn do_dead_code_unlinked(ir: &mut Ir) -> bool {
    signatures(ir).into_iter().fold(false, |progress, sig| {
        dead_code(ir, ir[sig].body, false) | progress
    })
}

/// All signatures of the global functions.
pub(crate) fn signatures(ir: &Ir) -> Vec<SigId> {
    ir.iter(ir.body)
        .filter_map(|node| match ir[node] {
            Inst::Function(function) => Some(&ir[function].signatures),
            _ => None,
        })
        .flatten()
        .copied()
        .collect()
}

fn dead_code(ir: &mut Ir, list: List, uniform_locations_assigned: bool) -> bool {
    let mut progress = false;
    for (var, uses) in Uses::of_list(ir, list).vars {
        if uses.referenced > uses.assigned || !uses.declared || ir[var].data.always_active_io {
            continue;
        }
        let mode = ir[var].data.mode;
        if !uses.assignments.is_empty() {
            if matches!(
                mode,
                VarMode::FunctionOut
                    | VarMode::FunctionInout
                    | VarMode::ShaderOut
                    | VarMode::ShaderStorage
            ) {
                continue;
            }
            for node in uses.assignments {
                ir.remove(node);
            }
            progress = true;
        }
        if matches!(mode, VarMode::Uniform | VarMode::ShaderStorage) {
            let var = &ir[var];
            if uniform_locations_assigned
                || var.constant_initializer.is_some()
                || var.is_in_buffer_block() && var.interface_packing() != Some(Packing::Packed)
                || var.ty.is_subroutine()
            {
                continue;
            }
        }
        if let Some(node) = ir[var].node {
            ir.remove(node);
        }
        progress = true;
    }
    progress
}

/// Removes assignments that are overwritten in the same basic block before anything reads them.
/// The result is the one of the last block only, like in the original.
pub fn do_dead_code_local(ir: &mut Ir) -> bool {
    let mut progress = false;
    for_basic_blocks(ir, ir.body, &mut |ir, first, last| {
        progress = dead_code_in_block(ir, first, last);
    });
    progress
}

/// An assignment that was not read completely yet.
struct Unread {
    var: VarId,
    node: NodeId,
    /// The components that nothing read.
    unused: u32,
}

#[derive(Default)]
struct Assignments(Vec<Unread>);

impl Assignments {
    /// Everything that a value reads is needed. The original looks at whole variables, also below a
    /// swizzle.
    fn read(&mut self, value: &Rvalue) {
        value.any(&mut |value| {
            if let Some(var) = value.as_var() {
                self.0.retain(|unread| unread.var != var);
            }
            false
        });
    }
}

impl Visitor for Assignments {
    fn enter_value(&mut self, _: &Ir, value: &Rvalue, _: At) -> Flow {
        self.read(value);
        Flow::Skip
    }

    fn leave(&mut self, ir: &Ir, node: NodeId) -> Flow {
        if let Inst::EmitVertex(_) = ir[node] {
            self.0
                .retain(|unread| ir[unread.var].data.mode != VarMode::ShaderOut);
        }
        Flow::Continue
    }
}

fn dead_code_in_block(ir: &mut Ir, first: NodeId, last: NodeId) -> bool {
    let mut progress = false;
    let mut assignments = Assignments::default();
    let mut next = Some(first);
    while let Some(node) = next {
        next = ir.next(node).filter(|_| node != last);
        if let Inst::Assign(_) = ir[node] {
            progress |= process_assignment(ir, node, &mut assignments);
        } else {
            visit_node(&mut assignments, ir, node);
        }
    }
    progress
}

fn process_assignment(ir: &mut Ir, node: NodeId, assignments: &mut Assignments) -> bool {
    let Inst::Assign(assign) = &ir[node] else {
        return false;
    };
    let whole = assign.whole_variable_written(ir);
    if assign.condition.is_none() && whole.is_some() && whole == assign.rhs.whole_variable() {
        ir.remove(node);
        return true;
    }
    assignments.read(&assign.rhs);
    if let Some(condition) = &assign.condition {
        assignments.read(condition);
    }
    assign.lhs.any(&mut |value| {
        if let Rvalue::Index(i) = value {
            assignments.read(&i.index);
        }
        false
    });
    let Some(var) = assign.lhs.variable_referenced() else {
        return false;
    };
    let write_mask = assign.write_mask;
    let mut progress = false;
    if assign.condition.is_none() {
        let ty = ir[var].ty;
        if assign.lhs.as_var().is_some() && (ty.is_scalar() || ty.is_vector()) {
            assignments.0.retain_mut(|unread| {
                if unread.var != var {
                    return true;
                }
                let remove = unread.unused & write_mask;
                let Inst::Assign(earlier) = &mut ir[unread.node] else {
                    return true;
                };
                if earlier.lhs.as_var().is_none() || remove == 0 {
                    return true;
                }
                progress = true;
                let before = earlier.write_mask;
                earlier.write_mask &= !remove;
                unread.unused &= !remove;
                if earlier.write_mask == 0 {
                    ir.remove(unread.node);
                    return false;
                }
                let mut components = [0; 4];
                let mut count = 0;
                for (from, i) in (0..4).filter(|i| before & 1 << i != 0).enumerate() {
                    if remove & 1 << i == 0 {
                        components[count] = from as u8;
                        count += 1;
                    }
                }
                let rhs = std::mem::replace(&mut earlier.rhs, Rvalue::Error);
                earlier.rhs = Rvalue::swizzle(rhs, components, count as u32);
                true
            });
        } else if whole.is_some() {
            assignments.0.retain(|unread| {
                if unread.var == var {
                    ir.remove(unread.node);
                    progress = true;
                }
                unread.var != var
            });
        }
    }
    assignments.0.push(Unread {
        var,
        node,
        unused: write_mask,
    });
    progress
}
