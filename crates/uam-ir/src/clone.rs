// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use std::collections::HashMap;

use crate::*;

/// Which copy belongs to a variable or a signature.
#[derive(Clone, Debug, Default)]
pub struct CloneMap {
    pub vars: HashMap<VarId, VarId>,
    pub sigs: HashMap<SigId, SigId>,
}

impl Ir {
    /// Copies a value. The types follow the types that the variables have now.
    pub fn copy_value(&self, value: &Rvalue) -> Rvalue {
        self.clone_value(value, &CloneMap::default())
    }

    /// Copies a value. Variables that are in the map are replaced by their copies, and the types
    /// follow the types that the variables have now.
    pub fn clone_value(&self, value: &Rvalue, map: &CloneMap) -> Rvalue {
        let boxed = |value: &Option<Rvalue>| value.as_ref().map(|v| self.clone_value(v, map));
        match value {
            Rvalue::Error | Rvalue::Constant(_) => value.clone(),
            Rvalue::Var(d) => self
                .deref(map.vars.get(&d.var).copied().unwrap_or(d.var))
                .into(),
            Rvalue::Index(i) => Rvalue::index(
                self.clone_value(&i.array, map),
                self.clone_value(&i.index, map),
            ),
            Rvalue::Field(f) => {
                let name = f.record.ty().members().get(f.field).map_or("", |m| m.name);
                Rvalue::field(self.clone_value(&f.record, map), name)
            }
            Rvalue::Expr(e) => {
                let operands = e.operands.iter().map(|o| self.clone_value(o, map));
                Rvalue::expr(e.op, e.ty, operands.collect())
            }
            Rvalue::Swizzle(s) => Rvalue::masked(self.clone_value(&s.value, map), s.mask),
            Rvalue::Texture(t) => Rvalue::Texture(Box::new(Texture {
                op: t.op,
                ty: t.ty,
                sampler: self.clone_value(&t.sampler, map),
                coordinate: boxed(&t.coordinate),
                projector: boxed(&t.projector),
                shadow_comparator: boxed(&t.shadow_comparator),
                offset: boxed(&t.offset),
                lod_info: match &t.lod_info {
                    LodInfo::None => LodInfo::None,
                    LodInfo::Lod(lod) => LodInfo::Lod(self.clone_value(lod, map)),
                    LodInfo::Grad(x, y) => {
                        LodInfo::Grad(self.clone_value(x, map), self.clone_value(y, map))
                    }
                },
            })),
        }
    }

    pub fn clone_var(&mut self, var: VarId, map: &mut CloneMap) -> VarId {
        let old = &self[var];
        let mut new = Variable::new(old.ty, old.name(), old.data.mode);
        new.data = old.data;
        new.change_interface_type(old.interface_type());
        new.max_ifc_array_access
            .clone_from(&old.max_ifc_array_access);
        new.state_slots.clone_from(&old.state_slots);
        new.constant_value.clone_from(&old.constant_value);
        new.constant_initializer
            .clone_from(&old.constant_initializer);
        let new = self.add_var(new);
        map.vars.insert(var, new);
        new
    }

    /// Copies an instruction with everything in it into a node that is in no list.
    pub fn clone_inst(&mut self, node: NodeId, map: &mut CloneMap) -> NodeId {
        let inst = match &self[node] {
            &Inst::Variable(var) => Inst::Variable(self.clone_var(var, map)),
            &Inst::Function(function) => Inst::Function(self.clone_function(function, map)),
            Inst::Assign(a) => Inst::Assign(Assign {
                lhs: self.clone_value(&a.lhs, map),
                rhs: self.clone_value(&a.rhs, map),
                condition: a.condition.as_ref().map(|c| self.clone_value(c, map)),
                write_mask: a.write_mask,
            }),
            // The original forgets the subroutine uniform here.
            Inst::Call(c) => Inst::Call(Call {
                callee: c.callee,
                return_deref: c.return_deref.as_ref().map(|r| self.clone_value(r, map)),
                args: c.args.iter().map(|a| self.clone_value(a, map)).collect(),
                sub_var: None,
            }),
            Inst::If(condition, then, otherwise) => {
                let (then, otherwise) = (*then, *otherwise);
                let condition = self.clone_value(condition, map);
                let then = self.clone_statements(then, map);
                Inst::If(condition, then, self.clone_statements(otherwise, map))
            }
            &Inst::Loop(body) => Inst::Loop(self.clone_statements(body, map)),
            Inst::Break => Inst::Break,
            Inst::Continue => Inst::Continue,
            Inst::Return(v) => Inst::Return(v.as_ref().map(|v| self.clone_value(v, map))),
            Inst::Discard(v) => Inst::Discard(v.as_ref().map(|v| self.clone_value(v, map))),
            Inst::EmitVertex(v) => Inst::EmitVertex(self.clone_value(v, map)),
            Inst::EndPrimitive(v) => Inst::EndPrimitive(self.clone_value(v, map)),
            Inst::Barrier => Inst::Barrier,
        };
        self.new_node(inst)
    }

    /// Copies all instructions of a list into a new one.
    pub fn clone_statements(&mut self, list: List, map: &mut CloneMap) -> List {
        let copy = self.new_list();
        let mut next = self.first(list);
        while let Some(node) = next {
            let node_copy = self.clone_inst(node, map);
            self.push_tail(copy, node_copy);
            next = self.next(node);
        }
        copy
    }

    /// Like [`Ir::clone_statements`], and calls in the copy go to functions of the copy.
    #[doc(alias = "clone_ir_list")]
    pub fn clone_list(&mut self, list: List) -> List {
        let mut map = CloneMap::default();
        let copy = self.clone_statements(list, &mut map);
        self.fix_calls(copy, &map);
        copy
    }

    /// Makes calls go to the copies of functions that are in the map.
    #[doc(alias = "fixup_function_calls")]
    pub fn fix_calls(&mut self, list: List, map: &CloneMap) {
        for node in self.nodes(list) {
            match &mut self[node] {
                Inst::Call(call) => {
                    if let Some(&sig) = map.sigs.get(&call.callee) {
                        call.callee = sig;
                    }
                }
                &mut Inst::If(_, then, otherwise) => {
                    self.fix_calls(then, map);
                    self.fix_calls(otherwise, map);
                }
                &mut Inst::Loop(body) => self.fix_calls(body, map),
                &mut Inst::Function(function) => {
                    for sig in self[function].signatures.clone() {
                        self.fix_calls(self[sig].body, map);
                    }
                }
                _ => {}
            }
        }
    }

    fn clone_function(&mut self, function: FuncId, map: &mut CloneMap) -> FuncId {
        let copy = Function {
            signatures: Vec::new(),
            ..self[function].clone()
        };
        let copy = self.add_function(copy);
        for sig in self[function].signatures.clone() {
            let sig_copy = self.clone_signature(sig, copy, map);
            map.sigs.insert(sig, sig_copy);
        }
        copy
    }

    /// Copies a signature with its body into another function.
    pub fn clone_signature(&mut self, sig: SigId, to: FuncId, map: &mut CloneMap) -> SigId {
        let copy = self.clone_prototype(sig, to, map);
        self[copy].is_defined = self[sig].is_defined;
        self[copy].body = self.clone_statements(self[sig].body, map);
        copy
    }

    /// Copies a signature without its body into another function.
    pub fn clone_prototype(&mut self, sig: SigId, to: FuncId, map: &mut CloneMap) -> SigId {
        let copy = self.add_signature(to, self[sig].return_type);
        for parameter in self[sig].parameters.clone() {
            let parameter = self.clone_var(parameter, map);
            self[copy].parameters.push(parameter);
        }
        self[copy].is_builtin = self[sig].is_builtin;
        self[copy].origin = Some(sig);
        copy
    }
}
