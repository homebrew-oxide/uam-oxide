// SPDX-License-Identifier: MIT
// Copyright (C) 2017 Ilia Mirkin

//! Computes `gl_GlobalInvocationID` and `gl_LocalInvocationIndex` from the values that the
//! hardware has.

use uam_ir::build::{add, mul, swizzle_x, swizzle_y, swizzle_z};
use uam_ir::visit::{At, Flow, VisitorMut, visit_list_mut};
use uam_ir::{Assign, Constant, Declared, Inst, Ir, Rvalue, SigId, StageInfo, VarId, VarMode};
use uam_types::Type;
use uam_types::slots::system_value;

use crate::{Program, global, main_signature};

#[doc(alias = "lower_cs_derived")]
pub(crate) fn lower(program: &mut Program) {
    let StageInfo::Compute {
        local_size,
        local_size_variable,
    } = program.info
    else {
        return;
    };
    let Some(main) = main_signature(&program.ir) else {
        return;
    };
    let body = program.ir.body;
    let mut lower = Lower {
        main,
        local_size: (!local_size_variable).then_some(local_size),
        inputs: None,
        global_id: None,
        local_index: None,
    };
    visit_list_mut(&mut lower, &mut program.ir, body);
}

#[derive(Clone)]
struct Inputs {
    group_size: Rvalue,
    group_id: Rvalue,
    local_id: Rvalue,
}

#[doc(alias = "lower_cs_derived_visitor")]
struct Lower {
    main: SigId,
    local_size: Option<[u32; 3]>,
    inputs: Option<Inputs>,
    global_id: Option<VarId>,
    local_index: Option<VarId>,
}

#[doc(alias = "add_system_value")]
fn system_value(ir: &mut Ir, location: i32, name: &str) -> VarId {
    let var = ir.new_var(Type::UVEC3, name, VarMode::SystemValue);
    let data = &mut ir[var].data;
    data.how_declared = Declared::Implicitly;
    data.read_only = true;
    data.location = location;
    data.explicit_location = true;
    let node = ir.new_node(Inst::Variable(var));
    ir.push_head(ir.body, node);
    var
}

impl Lower {
    #[doc(alias = "find_sysvals")]
    fn inputs(&mut self, ir: &mut Ir) -> Inputs {
        if let Some(inputs) = &self.inputs {
            return inputs.clone();
        }
        let size_name = match self.local_size {
            Some(_) => "gl_WorkGroupSize",
            None => "gl_LocalGroupSizeARB",
        };
        let group_size = global(ir, size_name);
        let mut find =
            |location, name| global(ir, name).unwrap_or_else(|| system_value(ir, location, name));
        let group_id = find(system_value::WORK_GROUP_ID, "gl_WorkGroupID");
        let local_id = find(system_value::LOCAL_INVOCATION_ID, "gl_LocalInvocationID");
        let group_size = match (group_size, self.local_size) {
            (Some(var), _) => ir.deref(var).into(),
            (None, None) => {
                let var = system_value(ir, system_value::LOCAL_GROUP_SIZE, size_name);
                ir.deref(var).into()
            }
            (None, Some(size)) => {
                let mut value = Constant::zero(Type::UVEC3);
                for (i, size) in size.into_iter().enumerate() {
                    value.set_u32(i, size);
                }
                value.into()
            }
        };
        let inputs = Inputs {
            group_size,
            group_id: ir.deref(group_id).into(),
            local_id: ir.deref(local_id).into(),
        };
        self.inputs.insert(inputs).clone()
    }

    /// Adds a variable that gets the value at the start of `main`.
    fn define(&self, ir: &mut Ir, value: Rvalue) -> VarId {
        let var = ir.new_var(value.ty(), "", VarMode::Temporary);
        let node = ir.new_node(Inst::Variable(var));
        ir.push_head(ir.body, node);
        let assign = Assign::new(ir.deref(var), value, None);
        let node = ir.new_node(Inst::Assign(assign));
        ir.push_head(ir[self.main].body, node);
        var
    }

    #[doc(alias = "make_gl_GlobalInvocationID")]
    fn global_id(&mut self, ir: &mut Ir) -> VarId {
        if let Some(var) = self.global_id {
            return var;
        }
        let Inputs {
            group_size,
            group_id,
            local_id,
        } = self.inputs(ir);
        let var = self.define(ir, add(mul(group_id, group_size), local_id));
        *self.global_id.insert(var)
    }

    #[doc(alias = "make_gl_LocalInvocationIndex")]
    fn local_index(&mut self, ir: &mut Ir) -> VarId {
        if let Some(var) = self.local_index {
            return var;
        }
        let inputs = self.inputs(ir);
        let size = || inputs.group_size.clone();
        let id = || inputs.local_id.clone();
        let z = mul(mul(swizzle_z(id()), swizzle_x(size())), swizzle_y(size()));
        let y = mul(swizzle_y(id()), swizzle_x(size()));
        let var = self.define(ir, add(add(y, z), swizzle_x(id())));
        *self.local_index.insert(var)
    }
}

impl VisitorMut for Lower {
    fn enter_value(&mut self, ir: &mut Ir, value: &mut Rvalue, _: At) -> Flow {
        if let Rvalue::Var(deref) = value
            && ir[deref.var].data.mode == VarMode::SystemValue
        {
            match ir[deref.var].data.location {
                system_value::GLOBAL_INVOCATION_ID => deref.var = self.global_id(ir),
                system_value::LOCAL_INVOCATION_INDEX => deref.var = self.local_index(ir),
                _ => {}
            }
        }
        Flow::Continue
    }
}
