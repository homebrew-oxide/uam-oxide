// SPDX-License-Identifier: MIT
// Copyright (C) 2015 Intel Corporation

use uam_ir::build::{Emitter, add};
use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut};
use uam_ir::{Assign, Call, Inst, Intrinsic, Ir, NodeId, Rvalue, VarId, VarMode};
use uam_types::{Packing, Type};

use crate::buffer_access::{
    Access, Accesses, Memory, Place, align, atomic_call, intrinsic, is_generic_atomic, temporaries,
};

/// Replaces reads and writes of variables that all invocations of a compute shader share by loads
/// and stores with an offset. Returns the size of all of them in bytes.
pub fn lower_shared_reference(ir: &mut Ir) -> u32 {
    let mut v = SharedReferences {
        offsets: Vec::new(),
        size: 0,
        progress: true,
    };
    let body = ir.body;
    while std::mem::take(&mut v.progress) {
        visit_list_mut(&mut v, ir, body);
    }
    v.size
}

struct SharedReferences {
    offsets: Vec<(VarId, u32)>,
    size: u32,
    progress: bool,
}

const PACKING: Packing = Packing::Std430;

impl SharedReferences {
    /// The place of something in a shared variable, `None` for anything else.
    fn place(&mut self, ir: &Ir, value: &Rvalue) -> Option<Place> {
        let var = value.variable_referenced()?;
        if ir[var].data.mode != VarMode::ShaderShared {
            return None;
        }
        let offset = self.offset(ir, var);
        Some(Place::new(ir, value, offset, PACKING))
    }

    /// The offset of a variable. The variables stand in the order in which they are used.
    #[doc(alias = "get_shared_offset")]
    fn offset(&mut self, ir: &Ir, var: VarId) -> u32 {
        if let Some(&(_, offset)) = self.offsets.iter().find(|(known, _)| *known == var) {
            return offset;
        }
        let ty = ir[var].ty;
        let offset = align(self.size, ty.std430_base_alignment(false));
        self.offsets.push((var, offset));
        self.size = offset.wrapping_add(ty.std430_size(false));
        offset
    }

    /// Writes to a temporary and stores that behind the assignment.
    #[doc(alias = "handle_assignment")]
    fn store(&mut self, ir: &mut Ir, node: NodeId, store: &mut Assign) {
        if ir.is_too_large() || !store.lhs.is_dereference() {
            return;
        }
        let Some(place) = self.place(ir, &store.lhs) else {
            return;
        };
        let ty = store.lhs.ty();
        let (value, base) = temporaries(&mut Emitter::before(ir, node), ty, place.offset);
        store.lhs = value.into();
        let mut insert = |ir: &mut Ir, part: Access| {
            let parameters = [
                (Type::UINT, "offset"),
                (part.value.ty(), "value"),
                (Type::UINT, "write_mask"),
            ];
            let name = "__intrinsic_store_shared";
            let callee = intrinsic(ir, name, Type::VOID, &parameters, Intrinsic::SharedStore);
            let call = ir.new_copy(Inst::Call(Call {
                callee,
                return_deref: None,
                args: vec![part.offset, part.value, part.mask.into()],
                sub_var: None,
            }));
            ir.insert_after(node, call);
        };
        Accesses {
            base,
            row_major: place.row_major,
            packing: PACKING,
            is_write: true,
            insert: &mut insert,
        }
        .emit(
            ir,
            &value.into(),
            place.const_offset,
            place.matrix,
            store.write_mask,
        );
        self.progress = true;
    }

    #[doc(alias = "lower_shared_atomic_intrinsic")]
    fn atomic(&mut self, ir: &mut Ir, call: &Call) -> Option<Inst> {
        if !is_generic_atomic(ir, call) {
            return None;
        }
        let place = self.place(ir, call.args.first()?)?;
        let offset = add(place.offset, place.const_offset);
        let memory = Memory {
            load: Intrinsic::SharedLoad,
            suffix: "shared",
        };
        Some(atomic_call(ir, call, &memory, vec![offset]))
    }
}

/// Loads a scalar or a vector to a new temporary.
#[doc(alias = "shared_load")]
fn load(to: &mut Emitter<'_>, ty: Type, offset: Rvalue) -> Rvalue {
    let parameters = [(Type::UINT, "offset_ref")];
    let name = "__intrinsic_load_shared";
    let callee = intrinsic(to.ir, name, ty, &parameters, Intrinsic::SharedLoad);
    let result = to.temp(ty);
    to.emit(Inst::Call(Call {
        callee,
        return_deref: Some(result.into()),
        args: vec![offset],
        sub_var: None,
    }));
    result.into()
}

impl VisitorMut for SharedReferences {
    const REPLACE: Replace = Replace::Enter;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        if ir.is_too_large() || !value.is_dereference() {
            return;
        }
        let Some(place) = self.place(ir, value) else {
            return;
        };
        let mut to = Emitter::before(ir, at.node);
        let (loaded, base) = temporaries(&mut to, value.ty(), place.offset);
        let mut insert = |ir: &mut Ir, part: Access| {
            let mut to = Emitter::before(ir, at.node);
            let value = load(&mut to, part.ty, part.offset);
            to.set(part.value, value);
        };
        Accesses {
            base,
            row_major: place.row_major,
            packing: PACKING,
            is_write: false,
            insert: &mut insert,
        }
        .emit(ir, &loaded.into(), place.const_offset, place.matrix, 0);
        *value = loaded.into();
        self.progress = true;
    }

    fn enter(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Assign(a) => self.store(ir, node, a),
            Inst::Call(call) => {
                if let Some(atomic) = self.atomic(ir, call) {
                    let atomic = ir.new_node(atomic);
                    ir.replace_with(node, atomic);
                    self.progress = true;
                    return Flow::Skip;
                }
            }
            _ => {}
        }
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }
}
