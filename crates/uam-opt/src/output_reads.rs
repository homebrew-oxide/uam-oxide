// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Vincent Lejeune
// Copyright (C) 2012 Intel Corporation

use std::collections::HashMap;

use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Inst, Ir, NodeId, Rvalue, SigId, VarId, VarMode};
use uam_types::Stage;

/// Uses temporaries in the place of outputs and copies them to the outputs at the end, because the
/// target cannot read outputs.
pub fn lower_output_reads(ir: &mut Ir, stage: Stage) {
    // Outputs are shared with other invocations there.
    if stage == Stage::TessCtrl {
        return;
    }
    let body = ir.body;
    let mut v = OutputReads {
        temporaries: HashMap::new(),
        copies: NameTable {
            slots: Vec::new(),
            count: 0,
        },
    };
    visit_list_mut(&mut v, ir, body);
}

struct OutputReads {
    temporaries: HashMap<VarId, VarId>,
    /// The outputs and their temporaries.
    copies: NameTable<(VarId, VarId)>,
}

impl OutputReads {
    /// Makes the assignments, in the order in which the original has them.
    fn copies(&self, ir: &mut Ir) -> Vec<NodeId> {
        let assigns: Vec<_> = self
            .copies
            .iter()
            .map(|&(output, temp)| Assign::new(ir.deref(output), ir.deref(temp), None))
            .collect();
        assigns
            .into_iter()
            .map(|assign| ir.new_node(Inst::Assign(assign)))
            .collect()
    }
}

impl VisitorMut for OutputReads {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        let Rvalue::Var(deref) = value else {
            return Flow::Continue;
        };
        let output = deref.var;
        let data = ir[output].data;
        if data.mode != VarMode::ShaderOut || data.fb_fetch_output {
            return Flow::Continue;
        }
        if let Some(&temp) = self.temporaries.get(&output) {
            deref.var = temp;
            return Flow::Continue;
        }
        let name = ir[output].name();
        let temp = ir.new_var(ir[output].ty, name, VarMode::Temporary);
        ir[temp].data.invariant = data.invariant;
        ir[temp].data.precise = data.precise;
        ir[temp].data.precision = data.precision;
        self.temporaries.insert(output, temp);
        self.copies.insert(name, (output, temp));
        if let Some(output) = ir[output].node {
            let declaration = ir.new_node(Inst::Variable(temp));
            ir.insert_after(output, declaration);
        }
        deref.var = temp;
        Flow::Continue
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        if let Inst::Return(_) | Inst::EmitVertex(_) = inst {
            for copy in self.copies(ir) {
                ir.insert_before(node, copy);
            }
        }
        Flow::Continue
    }

    fn leave_signature(&mut self, ir: &mut Ir, sig: SigId) -> Flow {
        if ir.function_name(sig) == "main" {
            for copy in self.copies(ir) {
                ir.push_tail(ir[sig].body, copy);
            }
        }
        Flow::Continue
    }
}

/// Things with names in the order that the hash table of the original has them in.
#[doc(alias = "hash_table")]
struct NameTable<T> {
    slots: Vec<Option<(u32, T)>>,
    count: usize,
}

/// How many entries there may be, the number of slots and the divisor for the second hash.
const HASH_SIZES: [(usize, u32, u32); 10] = [
    (2, 5, 3),
    (4, 7, 5),
    (8, 13, 11),
    (16, 19, 17),
    (32, 43, 41),
    (64, 73, 71),
    (128, 151, 149),
    (256, 283, 281),
    (512, 571, 569),
    (1024, 1153, 1151),
];

impl<T> NameTable<T> {
    /// The name must not be in the table for the same thing.
    fn insert(&mut self, name: &str, value: T) {
        let hash = name.bytes().fold(0x811c_9dc5, |hash: u32, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        // There are never as many outputs as the last size has room for.
        let size = HASH_SIZES.iter().find(|s| self.count < s.0);
        let &(_, slots, rehash) = size.unwrap_or(&HASH_SIZES[HASH_SIZES.len() - 1]);
        if self.slots.len() != slots as usize {
            let mut new = Vec::new();
            new.resize_with(slots as usize, || None);
            for entry in std::mem::replace(&mut self.slots, new)
                .into_iter()
                .flatten()
            {
                self.put(entry, slots, rehash);
            }
        }
        self.put((hash, value), slots, rehash);
        self.count += 1;
    }

    fn put(&mut self, entry: (u32, T), slots: u32, rehash: u32) {
        let mut slot = entry.0 % slots;
        while self.slots[slot as usize].is_some() {
            slot = (slot + 1 + entry.0 % rehash) % slots;
        }
        self.slots[slot as usize] = Some(entry);
    }

    fn iter(&self) -> impl Iterator<Item = &T> {
        self.slots.iter().flatten().map(|(_, value)| value)
    }
}
