// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

//! Checks the locations that the shader gives its inputs and outputs.

use uam_ir::{VarMode, Variable};
use uam_types::context::stage::{MAX_INPUT_COMPONENTS, MAX_OUTPUT_COMPONENTS};
use uam_types::slots::varying_slot::{MAX_VARYING, PATCH0, VAR0};
use uam_types::{BaseType, InterpMode, Stage, Type};

use crate::{Log, Program, globals};

/// The type of an input or output for one vertex.
#[doc(alias = "get_varying_type")]
pub(crate) fn varying_type(var: &Variable, stage: Stage) -> Type {
    let per_vertex = !var.data.patch
        && match var.data.mode {
            VarMode::ShaderOut => stage == Stage::TessCtrl,
            VarMode::ShaderIn => {
                matches!(stage, Stage::TessCtrl | Stage::TessEval | Stage::Geometry)
            }
            _ => false,
        };
    var.ty.element().filter(|_| per_vertex).unwrap_or(var.ty)
}

/// What variables that share a location must have in common.
#[derive(Clone, Copy)]
struct Qualifiers {
    interpolation: InterpMode,
    centroid: bool,
    sample: bool,
    patch: bool,
}

/// The variable at one component of a location.
#[doc(alias = "explicit_location_info")]
#[derive(Clone, Copy)]
struct Component<'a> {
    var: &'a Variable,
    is_integer: bool,
    bits: u32,
    qualifiers: Qualifiers,
}

type Locations<'a> = [[Option<Component<'a>>; 4]; MAX_VARYING as usize];

#[doc(alias = "validate_sso_explicit_locations")]
pub(crate) fn check_locations(program: &Program, log: &mut Log) {
    let ir = &program.ir;
    for (mode, connected_to) in [
        (VarMode::ShaderIn, Stage::Vertex),
        (VarMode::ShaderOut, Stage::Fragment),
    ] {
        if program.stage == connected_to {
            continue;
        }
        let mut locations = [[None; 4]; MAX_VARYING as usize];
        for var in globals(ir, mode).map(|var| &ir[var]) {
            if var.data.explicit_location
                && var.data.location >= VAR0
                && check_location(program.stage, var, &mut locations, log).is_none()
            {
                return;
            }
        }
    }
}

#[doc(alias = "validate_explicit_variable_location")]
fn check_location<'a>(
    stage: Stage,
    var: &'a Variable,
    locations: &mut Locations<'a>,
    log: &mut Log,
) -> Option<()> {
    let first = |patch| if patch { PATCH0 } else { VAR0 };
    let ty = varying_type(var, stage);
    let is_tess = matches!(stage, Stage::TessCtrl | Stage::TessEval);
    let index = var
        .data
        .location
        .wrapping_sub(first(is_tess && var.data.patch)) as u32;
    let limit = index.wrapping_add(ty.count_attribute_slots(false));
    let max = if var.data.mode == VarMode::ShaderOut {
        MAX_OUTPUT_COMPONENTS / 4
    } else {
        MAX_INPUT_COMPONENTS[stage as usize] / 4
    };
    if limit > max {
        log.error(&format!(
            "Invalid location {index} in {} shader\n",
            stage.name()
        ));
        return None;
    }
    let mut check = CheckAliasing {
        stage,
        var,
        locations,
        log,
    };
    let block = ty.without_array();
    if block.is_interface() {
        for member in block.members() {
            let location = member.location.wrapping_sub(first(member.patch)) as u32;
            let qualifiers = Qualifiers {
                interpolation: member.interpolation,
                centroid: member.centroid,
                sample: member.sample,
                patch: member.patch,
            };
            check.check(location, 0, location.wrapping_add(1), member.ty, qualifiers)?;
        }
        Some(())
    } else {
        let data = &var.data;
        let qualifiers = Qualifiers {
            interpolation: data.interpolation,
            centroid: data.centroid,
            sample: data.sample,
            patch: data.patch,
        };
        check.check(index, data.location_frac.into(), limit, ty, qualifiers)
    }
}

struct CheckAliasing<'a, 'b> {
    stage: Stage,
    var: &'a Variable,
    locations: &'b mut Locations<'a>,
    log: &'b mut Log,
}

impl CheckAliasing<'_, '_> {
    #[doc(alias = "check_location_aliasing")]
    fn check(
        &mut self,
        mut location: u32,
        mut component: u32,
        limit: u32,
        ty: Type,
        qualifiers: Qualifiers,
    ) -> Option<()> {
        let stage = self.stage.name();
        let direction = if self.var.data.mode == VarMode::ShaderIn {
            "in"
        } else {
            "out"
        };
        let inner = ty.without_array();
        let is_struct = inner.is_record();
        let new = Component {
            var: self.var,
            is_integer: inner.base.is_integer(),
            bits: bits(inner.base),
            qualifiers,
        };
        let mut last = if is_struct {
            4
        } else {
            component + u32::from(inner.vector_elements) * if inner.is_64bit() { 2 } else { 1 }
        };
        while location < limit {
            let mut index = 0;
            while index < 4 {
                let place = self
                    .locations
                    .get_mut(location as usize)
                    .map(|components| &mut components[index as usize]);
                let covered = (component..last).contains(&index);
                if let Some(Some(old)) = place.as_deref().copied() {
                    let old_is_struct = old.var.ty.without_array().is_record();
                    let (new_q, old_q) = (new.qualifiers, old.qualifiers);
                    let message = if old_is_struct || is_struct {
                        let name = if is_struct { self.var } else { old.var }.name();
                        format!(
                            "sharing the same location that don't have the same underlying \
                             numerical type. Struct variable '{name}', location {location}\n"
                        )
                    } else if covered {
                        format!(
                            "explicitly assigned to location {location} and component {index}\n"
                        )
                    } else {
                        let what = if old.is_integer != new.is_integer {
                            "underlying numerical type"
                        } else if old.bits != new.bits {
                            "underlying numerical bit size"
                        } else if old_q.interpolation != new_q.interpolation {
                            "interpolation qualification"
                        } else if (old_q.centroid, old_q.sample, old_q.patch)
                            != (new_q.centroid, new_q.sample, new_q.patch)
                        {
                            "auxiliary storage qualification"
                        } else {
                            ""
                        };
                        if what.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "sharing the same location that don't have the same {what}. \
                                 Location {location} component {index}.\n"
                            )
                        }
                    };
                    if !message.is_empty() {
                        self.log.error(&format!(
                            "{stage} shader has multiple {direction}puts {message}"
                        ));
                        return None;
                    }
                } else if covered && let Some(place) = place {
                    *place = Some(new);
                }
                index += 1;
                // The rest of a vector with 64-bit components is in the next location.
                if index == 4 && last > 4 {
                    last -= 4;
                    location += 1;
                    index = 0;
                    component = 0;
                }
            }
            location += 1;
        }
        Some(())
    }
}

#[doc(alias = "glsl_base_type_get_bit_size")]
fn bits(base: BaseType) -> u32 {
    if base.is_64bit() {
        64
    } else if base.is_16bit() {
        16
    } else {
        32
    }
}
