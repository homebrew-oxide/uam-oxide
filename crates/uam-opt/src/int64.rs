// SPDX-License-Identifier: MIT
// Copyright (C) 2016 Intel Corporation

use std::collections::HashMap;

use uam_ir::build::{Emitter, unop};
use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Call, Deref, Inst, Ir, Op, Rvalue, SigId, int64_function};
use uam_types::{BaseType, Type};

/// Replaces divisions of 64-bit integers by calls of functions that the target can run. The
/// functions stand in no list, so the calls have to be inlined.
///
/// The original can also do this for products and signs, which the target has instructions for.
pub fn lower_64bit_integer_instructions(ir: &mut Ir) -> bool {
    let mut v = LowerInt64 {
        functions: HashMap::new(),
        progress: false,
    };
    let body = ir.body;
    for node in ir.iter(body) {
        if let Inst::Function(function) = ir[node]
            && let Some(name) = ir[function].name.strip_prefix("__builtin_")
            && let Some(&sig) = ir[function].signatures.first()
        {
            v.functions.insert(name, sig);
        }
    }
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct LowerInt64 {
    /// By the name behind `__builtin_`.
    functions: HashMap<&'static str, SigId>,
    progress: bool,
}

/// Both halves of each component, the lower one first.
fn expand_source(to: &mut Emitter<'_>, value: Rvalue) -> Vec<Deref> {
    let ty = value.ty();
    let (op, half_type) = if ty.base == BaseType::Uint64 {
        (Op::UnpackUint2x32, Type::UVEC2)
    } else {
        (Op::UnpackInt2x32, Type::IVEC2)
    };
    let all = to.temp(ty);
    to.set(all, value);
    (0..ty.vector_elements)
        .map(|i| {
            let halves = to.temp(half_type);
            to.set(halves, unop(op, Rvalue::swizzle(all, [i, 0, 0, 0], 1)));
            halves
        })
        .collect()
}

#[doc(alias = "lower_op_to_function_call")]
fn call_for_components(
    to: &mut Emitter<'_>,
    callee: SigId,
    ty: Type,
    operands: Vec<Rvalue>,
) -> Rvalue {
    let (op, half_type) = if ty.base == BaseType::Uint64 {
        (Op::PackUint2x32, Type::UVEC2)
    } else {
        (Op::PackInt2x32, Type::IVEC2)
    };
    let sources: Vec<_> = operands.into_iter().map(|o| expand_source(to, o)).collect();
    let count = sources.iter().map(Vec::len).max().unwrap_or(0);
    let results: Vec<_> = (0..count)
        .map(|i| {
            let result = to.temp(half_type);
            let args = sources
                .iter()
                .map(|source| (*source.get(i).unwrap_or(&source[0])).into());
            let call = Call {
                callee,
                return_deref: Some(result.into()),
                args: args.collect(),
                sub_var: None,
            };
            to.emit(Inst::Call(call));
            result
        })
        .collect();
    let all = to.temp(ty);
    for (i, result) in results.into_iter().enumerate() {
        to.set_masked(all, unop(op, result), 1 << i);
    }
    all.into()
}

impl VisitorMut for LowerInt64 {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        let name = match (e.op, e.ty.base) {
            (Op::Div, BaseType::Uint64) => "udiv64",
            (Op::Div, _) => "idiv64",
            (Op::Mod, BaseType::Uint64) => "umod64",
            (Op::Mod, _) => "imod64",
            _ => return,
        };
        if !e.operands.iter().all(|o| o.ty().is_integer_64()) {
            return;
        }
        let callee = self.functions.get(name).copied().or_else(|| {
            let function = int64_function(ir, name)?;
            ir[function].signatures.first().copied()
        });
        let Some(callee) = callee else {
            return;
        };
        self.functions.insert(name, callee);
        let operands = std::mem::take(&mut e.operands);
        let mut to = Emitter::before(ir, at.node);
        *value = call_for_components(&mut to, callee, e.ty, operands);
        self.progress = true;
    }
}
