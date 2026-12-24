// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Checks the functions that subroutine uniforms can stand for.

use uam_ir::{Function, Inst, Ir};

use crate::uniforms::SubroutineUniforms;
use crate::{Log, Program};

#[doc(alias = "MAX_SUBROUTINES")]
const MAX_FUNCTIONS: usize = 256;

#[doc(alias = "MAX_SUBROUTINE_UNIFORM_LOCATIONS")]
const MAX_UNIFORM_LOCATIONS: u64 = 1024;

/// The functions that belong to subroutine types.
fn functions(ir: &Ir) -> impl Iterator<Item = &Function> {
    ir.iter(ir.body).filter_map(|node| match ir[node] {
        Inst::Function(function) => {
            Some(&ir[function]).filter(|function| !function.subroutine_types.is_empty())
        }
        _ => None,
    })
}

/// Tells whether there are such functions. The optimizations remove them.
#[doc(alias = "link_assign_subroutine_types")]
#[doc(alias = "verify_subroutine_associated_funcs")]
pub(crate) fn check_functions(program: &Program, log: &mut Log) -> bool {
    let ir = &program.ir;
    let mut checked: Vec<&Function> = Vec::new();
    for function in functions(ir) {
        if checked.len() == MAX_FUNCTIONS {
            log.error("Too many subroutine functions declared.\n");
            break;
        }
        let index = function.subroutine_index;
        if index != -1 && checked.iter().any(|other| other.subroutine_index == index) {
            log.error("each subroutine index qualifier in the shader must be unique\n");
            break;
        }
        checked.push(function);
    }
    let has_functions = !checked.is_empty();
    for function in checked {
        let signatures = function.signatures.iter();
        if signatures.filter(|&&sig| ir[sig].is_defined).count() > 1 {
            log.error(&format!(
                "{} shader contains two or more function definitions with name `{}', which is \
                 associated with a subroutine type.\n",
                program.stage.name(),
                function.name
            ));
            break;
        }
    }
    has_functions
}

#[doc(alias = "link_calculate_subroutine_compat")]
pub(crate) fn report_uniforms(uniforms: &SubroutineUniforms, log: &mut Log) {
    for &(_, elements, ty) in &uniforms.uniforms {
        // One message for each location, up to the number that is an error of its own.
        for _ in 0..u64::from(elements).min(MAX_UNIFORM_LOCATIONS + 1) {
            log.error(&format!(
                "subroutine uniform {} defined but no valid functions found\n",
                ty.name()
            ));
        }
    }
}

#[doc(alias = "check_subroutine_resources")]
pub(crate) fn check_locations(program: &Program, uniforms: &SubroutineUniforms, log: &mut Log) {
    if uniforms.locations > MAX_UNIFORM_LOCATIONS {
        log.error(&format!(
            "Too many {} shader subroutine uniforms\n",
            program.stage.name()
        ));
    }
}
