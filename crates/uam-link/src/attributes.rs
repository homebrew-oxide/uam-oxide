// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

//! Gives the inputs of a vertex shader and the outputs of a fragment shader their locations.

use uam_ir::visit::{At, Flow, Visitor, visit_list};
use uam_ir::{Ir, Rvalue, VarId, VarMode};
use uam_types::Stage;
use uam_types::context::stage::MAX_ATTRIBS;
use uam_types::context::{MAX_DRAW_BUFFERS, MAX_DUAL_SOURCE_DRAW_BUFFERS};
use uam_types::slots::{frag_result, vert_attrib};

use crate::order::sort;
use crate::{Log, Program, globals};

/// The bits below `count`.
fn mask(count: u32) -> u32 {
    if count >= 32 { !0 } else { (1 << count) - 1 }
}

#[doc(alias = "find_available_slots")]
fn find_slots(used: u32, count: u32) -> Option<u32> {
    (1..=32).contains(&count).then_some(())?;
    (0..=32 - count).find(|&first| mask(count) << first & used == 0)
}

/// Looks for a read or write of a variable with this name.
#[doc(alias = "find_deref_visitor")]
struct FindUse(&'static str);

impl Visitor for FindUse {
    fn enter_value(&mut self, ir: &Ir, value: &Rvalue, _: At) -> Flow {
        if value.as_var().is_some_and(|var| ir[var].name() == self.0) {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }
}

/// Checks the explicit locations and gives the others one if `assign` is set. `None` behind an
/// error.
#[doc(alias = "assign_attribute_or_color_locations")]
pub(crate) fn assign_locations(program: &mut Program, log: &mut Log, assign: bool) -> Option<()> {
    let is_vertex = program.stage == Stage::Vertex;
    let (max, base, mode, what) = match program.stage {
        Stage::Vertex => (
            MAX_ATTRIBS[Stage::Vertex as usize],
            vert_attrib::GENERIC0,
            VarMode::ShaderIn,
            "vertex shader input",
        ),
        Stage::Fragment => (
            MAX_DRAW_BUFFERS,
            frag_result::DATA0,
            VarMode::ShaderOut,
            "fragment shader output",
        ),
        _ => return Some(()),
    };
    let may_overlap = program.stage == Stage::Fragment && !program.is_es;
    let ir = &mut program.ir;
    let mut used = !mask(max);
    let mut doubles = 0;
    let mut assigned: Vec<VarId> = Vec::new();
    let mut to_assign: Vec<(u32, VarId)> = Vec::new();
    let vars: Vec<_> = globals(ir, mode).collect();
    for id in vars {
        let var = &mut ir[id];
        let name = var.name();
        if var.data.explicit_location {
            var.data.is_unmatched_generic_inout = false;
            if var.data.location >= max as i32 + base || var.data.location < 0 {
                let location = var.data.location;
                log.error(&format!(
                    "invalid explicit location {} specified for `{name}'\n",
                    if location < 0 {
                        location
                    } else {
                        location - base
                    }
                ));
                return None;
            }
        }
        if name == "gl_LastFragData" {
            continue;
        }
        let index = var.data.index;
        if !is_vertex
            && index >= 1
            && var.data.location - base >= MAX_DUAL_SOURCE_DRAW_BUFFERS as i32
        {
            log.error(&format!(
                "output location {} >= GL_MAX_DUAL_SOURCE_DRAW_BUFFERS with index {index} for \
                 {name}\n",
                var.data.location - base
            ));
            return None;
        }
        let slots = var.ty.count_attribute_slots(is_vertex);
        if var.data.location == -1 {
            if to_assign.len() as u32 >= max {
                log.error(&format!("too many {what}s (max {max})"));
                return None;
            }
            to_assign.push((slots, id));
            continue;
        }
        if var.data.location < base || index >= 1 {
            continue;
        }
        let first = (var.data.location - base) as u32;
        let use_mask = 1u32.wrapping_shl(slots).wrapping_sub(1);
        if first.wrapping_add(slots) > max {
            log.error(&format!(
                "insufficient contiguous locations available for {what} `{name}' {} {} {first}\n",
                used as i32, use_mask as i32
            ));
            return None;
        }
        if use_mask << first & used != 0 {
            if may_overlap {
                check_overlap(ir, &assigned, id, use_mask << first, what, log)?;
            } else {
                let message = format!(
                    "overlapping location is assigned to {what} `{name}' {} {} {first}\n",
                    used as i32, use_mask as i32
                );
                if !is_vertex || program.is_es && program.version >= 300 {
                    log.error(&message);
                    return None;
                }
                log.warning(&message);
            }
        }
        if may_overlap {
            assigned.push(id);
        }
        used |= use_mask << first;
        if ir[id].ty.without_array().is_dual_slot() {
            doubles |= use_mask << first;
        }
    }
    if !assign {
        return Some(());
    }
    let check_total = |used: u32, doubles: u32, log: &mut Log| {
        let total = (used & mask(max)).count_ones() + doubles.count_ones();
        if is_vertex && total > max {
            log.error(&format!(
                "attempt to use {total} vertex attribute slots only {max} available "
            ));
            return None;
        }
        Some(())
    };
    check_total(used, doubles, log)?;
    if to_assign.is_empty() {
        return Some(());
    }
    sort(&mut to_assign, &|a, b| {
        // The difference of unsigned numbers as a signed one.
        (b.0.wrapping_sub(a.0) as i32).cmp(&0)
    });
    if is_vertex && visit_list(&mut FindUse("gl_Vertex"), ir, ir.body) == Flow::Stop {
        used |= 1;
    }
    for (slots, id) in to_assign {
        let var = &mut ir[id];
        let Some(first) = find_slots(used, slots) else {
            log.error(&format!(
                "insufficient contiguous locations available for {what} `{}'\n",
                var.name()
            ));
            return None;
        };
        var.data.location = base + first as i32;
        var.data.is_unmatched_generic_inout = false;
        used |= mask(slots) << first;
        if var.ty.without_array().is_dual_slot() {
            doubles |= mask(slots) << first;
        }
    }
    check_total(used, doubles, log)
}

/// Outputs of a fragment shader can share a location if they have different components.
fn check_overlap(
    ir: &Ir,
    assigned: &[VarId],
    var: VarId,
    slots: u32,
    what: &str,
    log: &mut Log,
) -> Option<()> {
    let var = &ir[var];
    let ty = var.ty.without_array();
    for other in assigned.iter().map(|&other| &ir[other]) {
        let first = (other.data.location - frag_result::DATA0) as u32;
        let count = other.ty.count_attribute_slots(false);
        let other_slots = 1u32.wrapping_shl(count).wrapping_sub(1).wrapping_shl(first);
        if other_slots & slots == 0 {
            continue;
        }
        let other_ty = other.ty.without_array();
        if other_ty.base != ty.base {
            log.error(&format!(
                "types do not match for aliased {what}s {} and {}\n",
                other.name(),
                var.name()
            ));
            return None;
        }
        let components = |elements: u8, first: u8| mask(elements.into()).wrapping_shl(first.into());
        if components(other_ty.vector_elements, other.data.location_frac)
            & components(ty.vector_elements, var.data.location_frac)
            != 0
        {
            log.error(&format!(
                "overlapping component is assigned to {what}s {} and {} (component={})\n",
                other.name(),
                var.name(),
                var.data.location_frac
            ));
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_slots() {
        assert_eq!(find_slots(0, 0), None);
        assert_eq!(find_slots(0, 33), None);
        assert_eq!(find_slots(0, 32), Some(0));
        assert_eq!(find_slots(0b1011, 1), Some(2));
        assert_eq!(find_slots(0b1011, 2), Some(4));
        assert_eq!(find_slots(!0 >> 1, 1), Some(31));
        assert_eq!(find_slots(!0 >> 1, 2), None);
    }
}
