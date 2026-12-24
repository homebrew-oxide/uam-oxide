// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

//! Gives the inputs and outputs that connect two stages their locations.

use std::cmp::Ordering;
use std::collections::HashMap;

use uam_ir::{Ir, VarId, VarMode};
use uam_types::context::{MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS, MAX_VARYING};
use uam_types::slots::varying_slot::{TESS_MAX, VAR0};
use uam_types::{BaseType, Stage, Type};

use crate::explicit::varying_type;
use crate::order::sort;
use crate::resource::{
    Part, PartCounter, ResourceVisitor, visit_variable, visit_variable_as, visited_type,
};
use crate::{Log, Program, frag_data, globals};

/// `None` behind an error that stops the linker.
#[doc(alias = "link_varyings")]
pub(crate) fn link(program: &mut Program, strides: [u32; 4], log: &mut Log) -> Option<()> {
    match program.stage {
        Stage::Compute => {}
        Stage::Fragment => {
            frag_data::lower(&mut program.ir);
            assign_locations(program, VarMode::ShaderIn, Vec::new(), log)?;
        }
        _ => {
            let names = captured_names(program, log)?;
            let captured = assign_locations(program, VarMode::ShaderOut, names, log)?;
            assign_locations(program, VarMode::ShaderIn, Vec::new(), log)?;
            check_buffers(captured, strides, log)?;
        }
    }
    Some(())
}

/// Sorts the variables, so that the locations do not depend on the order of the declarations.
#[doc(alias = "canonicalize_shader_io")]
fn sort_variables(ir: &mut Ir, mode: VarMode) {
    let mut vars: Vec<_> = globals(ir, mode).collect();
    if vars.len() > 256 {
        return;
    }
    sort(&mut vars, &|&a, &b| {
        let (a, b) = (&ir[a], &ir[b]);
        match (a.data.explicit_location, b.data.explicit_location) {
            (true, true) => b.data.location.cmp(&a.data.location),
            (false, false) => b.name().cmp(a.name()),
            (a, b) => a.cmp(&b),
        }
    });
    for var in vars {
        if let Some(node) = ir[var].node {
            ir.remove(node);
            ir.push_head(ir.body, node);
        }
    }
}

/// The locations that explicit ones take, one bit for each.
#[doc(alias = "reserved_varying_slot")]
fn reserved(program: &Program, mode: VarMode) -> u64 {
    let mut slots = 0;
    for var in globals(&program.ir, mode).map(|var| &program.ir[var]) {
        if var.data.explicit_location && var.data.location >= VAR0 {
            let ty = varying_type(var, program.stage);
            let is_attribute = mode == VarMode::ShaderIn && program.stage == Stage::Vertex;
            let first = u64::from((var.data.location - VAR0) as u32);
            let end = first + u64::from(ty.count_attribute_slots(is_attribute));
            for slot in first..end.min((TESS_MAX - VAR0) as u64) {
                slots |= 1 << slot;
            }
        }
    }
    slots
}

fn align(components: u64) -> u64 {
    components.next_multiple_of(4)
}

/// Gives the variables of one direction a location if they have none.
#[doc(alias = "assign_varying_locations")]
fn assign_locations(
    program: &mut Program,
    mode: VarMode,
    names: Vec<String>,
    log: &mut Log,
) -> Option<Vec<Captured>> {
    const END: u64 = MAX_VARYING as u64 * 4;
    let reserved = reserved(program, mode);
    let ir = &mut program.ir;
    sort_variables(ir, mode);
    let mut matches: Vec<_> = globals(ir, mode).collect();
    matches.retain(|&var| {
        let data = &mut ir[var].data;
        let matches = data.is_unmatched_generic_inout && !data.explicit_location;
        data.is_unmatched_generic_inout &= !matches;
        matches
    });
    let captured = find_captured(program, names, log)?;
    let ir = &mut program.ir;
    // The original finds all of them equal, but its sort moves equal elements.
    sort(&mut matches, &|_, _| Ordering::Equal);
    let mut next = 0;
    let mut next_patch = END;
    for var in matches {
        let var = &mut ir[var];
        let slots = varying_type(var, program.stage).count_attribute_slots(false);
        let components = 4 * u64::from(slots);
        let location = if var.data.patch {
            &mut next_patch
        } else {
            &mut next
        };
        *location = align(*location);
        let mut last = (*location + components).wrapping_sub(1);
        while last < END {
            let count = last / 4 + 1 - *location / 4;
            let slots = ((1u64 << count) - 1) << (*location / 4);
            if reserved & slots == 0 {
                break;
            }
            *location = align(*location + 1);
            last = (*location + components).wrapping_sub(1);
        }
        if !var.data.patch && last >= END {
            log.error(&format!(
                "insufficient contiguous locations available for {} it is possible an array or \
                 struct could not be packed between varyings with explicit locations. Try using \
                 an explicit location for arrays and structs.",
                var.name()
            ));
        }
        var.data.location = VAR0.wrapping_add((*location / 4) as i32);
        var.data.location_frac = 0;
        *location = last.wrapping_add(1);
    }
    captured
        .into_iter()
        .map(|found| found.place(&program.ir, log))
        .collect()
}

/// The names of the parts of a variable, with the number of components in front of each.
#[derive(Default)]
struct Names(Vec<(String, Type, u32)>);

impl ResourceVisitor for Names {
    fn part(&mut self, part: Part) {
        let offset = self.0.last().map_or(0, |(_, ty, offset)| {
            offset.wrapping_add(ty.component_slots())
        });
        self.0.push((part.name.to_owned(), part.ty, offset));
    }
}

/// The names of the outputs that are captured in a buffer. Nothing captures them, but the original
/// checks them.
#[doc(alias = "process_xfb_layout_qualifiers")]
fn captured_names(program: &Program, log: &mut Log) -> Option<Vec<String>> {
    /// More than this are too many outputs in any case.
    const MAX: u64 = 1 << 16;
    let outputs = || globals(&program.ir, VarMode::ShaderOut).map(|var| &program.ir[var]);
    let mut names = Vec::new();
    if !outputs().any(|var| var.data.explicit_xfb_offset) {
        return Some(names);
    }
    // All outputs are visited to find the captured ones.
    let mut counter = PartCounter::default();
    let mut count = 0u64;
    for var in outputs() {
        count = count.saturating_add(counter.count(visited_type(var)));
        if count > MAX {
            log.error(&format!("output `{}' is too large\n", var.name()));
            return None;
        }
    }
    for var in outputs() {
        if !var.data.explicit_xfb_offset || var.ty.varying_count() == 0 {
            continue;
        }
        let mut parts = Names::default();
        visit_variable(&mut parts, var);
        names.extend(parts.0.into_iter().map(|(name, ..)| name));
    }
    Some(names)
}

/// A captured name and the part of an output that belongs to it.
#[doc(alias = "tfeedback_candidate")]
struct Found {
    name: String,
    /// Where the index at the end of the name starts, and the index.
    subscript: Option<(usize, u32)>,
    var: VarId,
    ty: Type,
    /// Number of components in front of it.
    offset: u32,
}

/// Splits `name[1]` at the bracket.
#[doc(alias = "parse_program_resource_name")]
fn subscript(name: &str) -> Option<(usize, u32)> {
    let start = name.rfind('[')?;
    let index = name[start + 1..].strip_suffix(']')?;
    Some((start, index.parse().ok()?))
}

/// Looks for the outputs behind the names and keeps them alive.
fn find_captured(program: &mut Program, names: Vec<String>, log: &mut Log) -> Option<Vec<Found>> {
    let mut candidates = HashMap::new();
    // The original does not look at control shaders of OpenGL ES.
    if !names.is_empty() && !(program.is_es && program.stage == Stage::TessCtrl) {
        for id in globals(&program.ir, VarMode::ShaderOut) {
            let var = &program.ir[id];
            let mut ty = visited_type(var);
            if program.stage == Stage::TessCtrl && !var.data.patch {
                ty = ty.element().unwrap_or(ty);
            }
            let mut parts = Names::default();
            visit_variable_as(&mut parts, var, ty);
            candidates
                .extend({ parts.0.into_iter() }.map(|(name, ty, offset)| (name, (id, ty, offset))));
        }
    }
    let mut found = Vec::new();
    for name in names {
        let subscript = subscript(&name);
        let end = subscript.map_or(name.len(), |(start, _)| start);
        let Some(&(var, ty, offset)) = candidates.get(&name[..end]) else {
            log.error(&format!("Transform feedback varying {name} undeclared."));
            return None;
        };
        let data = &mut program.ir[var].data;
        data.always_active_io = true;
        data.is_xfb_only |= data.is_unmatched_generic_inout;
        found.push(Found {
            name,
            subscript,
            var,
            ty,
            offset,
        });
    }
    Some(found)
}

/// A part of an output with its place in a buffer.
#[doc(alias = "tfeedback_decl")]
struct Captured {
    name: String,
    buffer: u32,
    /// In bytes.
    offset: u32,
    components: u32,
    is_64bit: bool,
    stream: u32,
}

impl Found {
    #[doc(alias = "assign_location")]
    fn place(self, ir: &Ir, log: &mut Log) -> Option<Captured> {
        let element = self.ty.element();
        let ty = element.unwrap_or(self.ty);
        let mut size = if element.is_some() { self.ty.length } else { 1 };
        if let Some((start, index)) = self.subscript {
            let name = &self.name;
            if element.is_none() {
                log.error(&format!(
                    "Transform feedback varying {name} requested, but {} is not an array.",
                    &name[..start]
                ));
                return None;
            }
            if index >= size {
                log.error(&format!(
                    "Transform feedback varying {name} has index {index}, but the array size is \
                     {size}."
                ));
                return None;
            }
            size = 1;
        }
        let index = self.subscript.map_or(0, |(_, index)| index);
        let bytes = if ty.without_array().is_64bit() { 8 } else { 4 };
        let is_64bit = matches!(
            ty.base,
            BaseType::Double | BaseType::Int64 | BaseType::Uint64
        );
        let data = &ir[self.var].data;
        Some(Captured {
            name: self.name,
            buffer: data.xfb_buffer,
            offset: { data.offset }
                .wrapping_add(index.wrapping_mul(bytes))
                .wrapping_add(self.offset.wrapping_mul(bytes)),
            components: { ty.components() }
                .wrapping_mul(size)
                .wrapping_mul(if is_64bit { 2 } else { 1 }),
            is_64bit,
            stream: data.stream,
        })
    }
}

/// Checks that the captured outputs fit into the buffers.
#[doc(alias = "store_tfeedback_info")]
fn check_buffers(mut captured: Vec<Captured>, strides: [u32; 4], log: &mut Log) -> Option<()> {
    let difference = |a: u32, b: u32| (a.wrapping_sub(b) as i32).cmp(&0);
    sort(&mut captured, &|a, b| {
        difference(a.buffer, b.buffer).then(difference(a.offset, b.offset))
    });
    let mut stream = None;
    let mut buffer = captured.first().map_or(0, |c| c.buffer);
    for c in captured {
        if c.buffer != buffer {
            buffer = c.buffer;
            stream = None;
        }
        let first_stream = *stream.get_or_insert(c.stream);
        if first_stream != c.stream {
            log.error(&format!(
                "Transform feedback can't capture varyings belonging to different vertex streams \
                 in a single buffer. Varying {} writes to buffer from stream {}, other varyings \
                 in the same buffer write from stream {first_stream}.",
                c.name, c.stream
            ));
            return None;
        }
        let end = (c.offset / 4).wrapping_add(c.components);
        let explicit = strides.get(buffer as usize).map_or(0, |stride| stride / 4);
        if explicit != 0 {
            if c.is_64bit && explicit % 2 != 0 {
                log.error(&format!(
                    "invalid qualifier xfb_stride={} must be a multiple of 8 as its applied to a \
                     type that is or contains a double.",
                    explicit * 4
                ));
                return None;
            }
            if end > explicit {
                log.error(&format!(
                    "xfb_offset ({}) overflows xfb_stride ({}) for buffer ({buffer})",
                    end.wrapping_mul(4) as i32,
                    explicit * 4
                ));
                return None;
            }
        }
        let stride = if explicit != 0 { explicit } else { end };
        if stride > MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS {
            log.error("The MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS limit has been exceeded.");
            return None;
        }
    }
    Some(())
}
