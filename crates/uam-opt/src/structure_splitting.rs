// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use uam_ir::build::Emitter;
use uam_ir::visit::{
    At, Flow, Replace, Visitor, VisitorMut, replace_in_inst, visit_list, visit_list_mut,
};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};

/// Replaces structures whose members are only used one by one by a variable for each member.
pub fn do_structure_splitting(ir: &mut Ir) -> bool {
    let mut structures = Structures::default();
    visit_list(&mut structures, ir, ir.body);
    let split: Vec<_> = structures
        .0
        .into_iter()
        .filter(|s| s.declared && !s.whole)
        .map(|s| s.var)
        .collect();
    if split.is_empty() {
        return false;
    }
    let mut members = HashMap::new();
    for var in split {
        let Some(node) = ir[var].node else {
            continue;
        };
        let mut parts = Vec::new();
        for member in ir[var].ty.members() {
            let name = format!("{}_{}", ir[var].name(), member.name);
            let part = ir.new_var(member.ty, &name, ir[var].data.mode);
            if member.ty.without_array().is_image() {
                let data = &mut ir[part].data;
                data.memory_read_only = member.memory_read_only;
                data.memory_write_only = member.memory_write_only;
                data.memory_coherent = member.memory_coherent;
                data.memory_volatile = member.memory_volatile;
                data.memory_restrict = member.memory_restrict;
                data.image_format = member.image_format;
            }
            parts.push(part);
            Emitter::before(ir, node).emit(Inst::Variable(part));
        }
        ir.remove(node);
        members.insert(var, parts);
    }
    let body = ir.body;
    visit_list_mut(&mut Split { members }, ir, body);
    true
}

struct Structure {
    var: VarId,
    declared: bool,
    /// Whether something uses it as a whole.
    whole: bool,
}

#[derive(Default)]
struct Structures(Vec<Structure>);

impl Structures {
    fn entry(&mut self, ir: &Ir, var: VarId) -> Option<&mut Structure> {
        if !ir[var].ty.is_record()
            || matches!(
                ir[var].data.mode,
                VarMode::Uniform | VarMode::ShaderStorage | VarMode::ShaderIn | VarMode::ShaderOut
            )
        {
            return None;
        }
        let known = self.0.iter().position(|s| s.var == var);
        let index = known.unwrap_or_else(|| {
            self.0.push(Structure {
                var,
                declared: false,
                whole: false,
            });
            self.0.len() - 1
        });
        self.0.get_mut(index)
    }
}

impl Visitor for Structures {
    fn variable(&mut self, ir: &Ir, var: VarId) -> Flow {
        if let Some(structure) = self.entry(ir, var) {
            structure.declared = true;
        }
        Flow::Continue
    }

    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        match value {
            Rvalue::Field(_) => return Flow::Skip,
            Rvalue::Var(d) => {
                if let Some(structure) = self.entry(ir, d.var) {
                    structure.whole = true;
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn enter(&mut self, ir: &Ir, node: NodeId) -> Flow {
        match &ir[node] {
            Inst::Assign(_) if self.0.is_empty() => Flow::Skip,
            // A copy of one structure to another one becomes a copy of each member.
            Inst::Assign(Assign {
                lhs: Rvalue::Var(_),
                rhs: Rvalue::Var(_),
                condition: None,
                ..
            }) => Flow::Skip,
            _ => Flow::Continue,
        }
    }

    fn enter_signature(&mut self, ir: &Ir, sig: SigId) -> Flow {
        visit_list(self, ir, ir[sig].body);
        Flow::Skip
    }
}

struct Split {
    members: HashMap<VarId, Vec<VarId>>,
}

impl Split {
    fn split_deref(&self, ir: &Ir, value: &mut Rvalue) {
        if let Rvalue::Field(field) = value
            && let Some(var) = field.record.as_var()
            && let Some(members) = self.members.get(&var)
        {
            *value = ir.deref(members[field.field]).into();
        }
    }
}

impl VisitorMut for Split {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) {
        self.split_deref(ir, value);
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        let Inst::Assign(assign) = inst else {
            replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        };
        let members = |value: &Rvalue| value.as_var().and_then(|var| self.members.get(&var));
        let (lhs, rhs) = (members(&assign.lhs), members(&assign.rhs));
        if (lhs.is_none() && rhs.is_none()) || assign.condition.is_some() {
            self.split_deref(ir, &mut assign.lhs);
            replace_in_inst(self, ir, node, inst);
            return Flow::Continue;
        }
        for (i, member) in assign.rhs.ty().members().iter().enumerate() {
            if ir.is_too_large() {
                break;
            }
            let part = |parts: Option<&Vec<VarId>>, whole: &Rvalue| match parts {
                Some(parts) => ir.deref(parts[i]).into(),
                None => Rvalue::field(ir.copy_value(whole), member.name),
            };
            let copy = Assign::new(part(lhs, &assign.lhs), part(rhs, &assign.rhs), None);
            let copy = ir.new_copy(Inst::Assign(copy));
            ir.insert_before(node, copy);
        }
        ir.remove(node);
        Flow::Continue
    }
}
