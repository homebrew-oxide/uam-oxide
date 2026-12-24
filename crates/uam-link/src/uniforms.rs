// SPDX-License-Identifier: MIT
// Copyright (C) 2011 Intel Corporation

//! Collects the uniforms of a program and numbers them.

use std::collections::{BTreeMap, HashMap};

use uam_ir::visit::visit_list_mut;
use uam_ir::{Block, Declared, Ir, VarMode, Variable};
use uam_types::context::MAX_USER_ASSIGNABLE_UNIFORM_LOCATIONS;
use uam_types::{BaseType, Type};

use crate::resource::{Part, PartCounter, ResourceVisitor, visit_type, visit_variable};
use crate::types::UpdateTypes;
use crate::{Log, Program, Uniform, all_globals, globals};

/// Shrinks arrays to the elements that the shader uses.
#[doc(alias = "update_array_sizes")]
fn shrink_arrays(ir: &mut Ir) {
    let mut accesses: HashMap<&str, i32> = HashMap::new();
    for var in all_globals(ir).map(|var| &ir[var]) {
        let access = accesses.entry(var.name()).or_insert(-1);
        *access = var.data.max_array_access.max(*access);
    }
    let mut changed = false;
    let vars: Vec<_> = globals(ir, VarMode::Uniform).collect();
    for var in vars {
        let var = &mut ir[var];
        let Some(element) = var.ty.element() else {
            continue;
        };
        if var.is_in_buffer_block()
            || var.ty.contains_atomic()
            || var.ty.contains_subroutine()
            || var.constant_initializer.is_some()
        {
            continue;
        }
        let length = accesses[var.name()].wrapping_add(1) as u32;
        if length != var.ty.length {
            if let Some(slots) = var.state_slots.len().checked_div(var.ty.length as usize) {
                var.state_slots.truncate(slots * length as usize);
            }
            var.ty = Type::array(element, length);
            changed = true;
        }
    }
    if changed {
        visit_list_mut(&mut UpdateTypes, ir, ir.body);
    }
}

/// Makes the location of a member of a block without an instance name the index of its first part
/// in the block.
#[doc(alias = "link_update_uniform_buffer_variables")]
fn link_block_members(ir: &mut Ir, mode: VarMode, blocks: &[Block]) {
    // Names up to a dot or a bracket stand for structures and for arrays of them.
    let mut indexes = HashMap::new();
    for block in blocks {
        for (i, member) in block.members.iter().enumerate() {
            let name = member.name.as_str();
            indexes.entry((None, name)).or_insert(i);
            for end in ['.', '['] {
                if let Some((start, _)) = name.split_once(end) {
                    indexes.entry((Some(end), start)).or_insert(i);
                }
            }
        }
    }
    let vars: Vec<_> = globals(ir, mode).collect();
    for var in vars {
        let var = &mut ir[var];
        if !var.is_in_buffer_block() {
            continue;
        }
        if var.is_interface_instance() {
            var.data.location = 0;
            continue;
        }
        let end = if var.ty.is_record() {
            Some('.')
        } else if var.ty.is_array_of_arrays() || var.ty.without_array().is_record() {
            Some('[')
        } else {
            None
        };
        if let Some(&index) = indexes.get(&(end, var.name())) {
            var.data.location = index as i32;
        }
    }
}

fn is_uniform(var: &Variable) -> bool {
    matches!(var.data.mode, VarMode::Uniform | VarMode::ShaderStorage)
}

/// Visits the parts of a uniform. An instance of a block counts once, also if it is an array.
fn visit_uniform(v: &mut impl ResourceVisitor, var: &Variable) {
    match var.interface_type() {
        Some(block) if var.is_interface_instance() => visit_type(v, block, block.name()),
        _ => visit_variable(v, var),
    }
}

/// Numbers of things that have a limit.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counts {
    pub samplers: u64,
    pub images: u64,
    /// Components of uniforms that are in no block.
    pub components: u64,
}

/// Gives each name a number. Hidden uniforms come behind all others.
#[doc(alias = "count_uniform_size")]
#[derive(Default)]
struct Number {
    counts: Counts,
    names: HashMap<String, usize>,
    visible: usize,
    hidden: Vec<String>,
    is_hidden: bool,
    bindless: bool,
    in_block: bool,
    in_storage_block: bool,
}

impl ResourceVisitor for Number {
    fn part(&mut self, part: Part) {
        let ty = part.ty;
        let words = u64::from(ty.component_slots());
        let counts = if ty.contains_subroutine() {
            false
        } else if ty.contains_sampler() && !self.bindless {
            self.counts.samplers += words / 2;
            false
        } else if ty.contains_image() && !self.bindless {
            self.counts.images += words / 2;
            !self.in_storage_block
        } else {
            !self.in_block
        };
        if counts {
            self.counts.components += words;
        }
        if self.names.contains_key(part.name) {
            return;
        }
        let number = if self.is_hidden {
            self.hidden.push(part.name.to_owned());
            usize::MAX
        } else {
            self.visible += 1;
            self.visible - 1
        };
        self.names.insert(part.name.to_owned(), number);
    }
}

/// Fills in the uniforms.
#[doc(alias = "parcel_out_uniform_storage")]
struct Fill<'a> {
    names: &'a HashMap<String, usize>,
    uniforms: Vec<Option<Uniform>>,
    next: OpaqueIndexes,
    var: VarUse,
    /// Subroutine uniforms with their location.
    subroutines: Vec<(Option<u32>, u32, Type)>,
    /// Locations of uniforms without an explicit one.
    locations: u64,
}

#[derive(Default)]
struct OpaqueIndexes {
    samplers: u32,
    images: u32,
    bindless_samplers: u32,
    bindless_images: u32,
    subroutines: u32,
}

/// The variable whose parts are visited.
#[derive(Default)]
struct VarUse {
    in_block: bool,
    bindless: bool,
    /// Where the next part is if the shader gives the variable a location.
    location: Option<u32>,
    count: u32,
    first: Option<usize>,
    /// The next index for each member of an array of structures. The name is without indexes.
    members: HashMap<String, u32>,
}

/// A name without everything in brackets.
fn without_indexes(name: &str) -> String {
    let mut parts = name.split('[');
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        result.push_str(part.split_once(']').map_or(part, |(_, rest)| rest));
    }
    result
}

impl VarUse {
    /// The elements of a member of an array of structures stand one after the other.
    #[doc(alias = "set_opaque_indices")]
    fn opaque_index(&mut self, next: &mut u32, name: &str, elements: u32) -> u8 {
        let elements = elements.max(1);
        if self.count <= 1 {
            let index = *next as u8;
            *next = next.wrapping_add(elements);
            return index;
        }
        let member = self.members.entry(without_indexes(name));
        let member = member.or_insert_with(|| {
            let index = *next;
            *next = next.wrapping_add(elements.wrapping_mul(self.count));
            index
        });
        let index = *member as u8;
        *member = elements.wrapping_add(index.into());
        index
    }
}

impl ResourceVisitor for Fill<'_> {
    fn set_record_array_count(&mut self, count: u32) {
        self.var.count = count;
    }

    #[doc(alias = "visit_field")]
    fn part(&mut self, part: Part) {
        let Some(&id) = self.names.get(part.name) else {
            return;
        };
        let (ty, array_elements) = match part.ty.element() {
            Some(element) => (element, part.ty.length),
            None => (part.ty, 0),
        };
        let next = match (ty.base, self.var.bindless) {
            (BaseType::Sampler, false) => Some(&mut self.next.samplers),
            (BaseType::Sampler, true) => Some(&mut self.next.bindless_samplers),
            (BaseType::Image, false) => Some(&mut self.next.images),
            (BaseType::Image, true) => Some(&mut self.next.bindless_images),
            _ => None,
        };
        let mut opaque_index =
            next.map(|next| self.var.opaque_index(next, part.name, array_elements));
        if ty.is_subroutine() {
            opaque_index = Some(self.next.subroutines as u8);
            self.next.subroutines = self.next.subroutines.wrapping_add(array_elements.max(1));
        }
        if !self.var.in_block {
            self.var.first.get_or_insert(id);
        }
        let builtin = part.name.starts_with("gl_");
        if let Some(uniform) = &mut self.uniforms[id]
            && (builtin || !uniform.in_block)
        {
            uniform.array_elements = array_elements;
            uniform.opaque_index = opaque_index;
            return;
        }
        let elements = array_elements.max(1);
        let location = self.var.location;
        if let Some(location) = &mut self.var.location {
            *location = location.wrapping_add(elements);
        }
        if ty.is_subroutine() {
            self.subroutines.push((location, elements, ty));
        } else if location.is_none() && !builtin && !self.var.in_block {
            self.locations += u64::from(elements);
        }
        self.uniforms[id] = Some(Uniform {
            name: part.name.to_owned(),
            ty,
            array_elements,
            opaque_index,
            in_block: self.var.in_block,
        });
    }
}

/// Subroutine uniforms with their locations.
#[doc(alias = "SubroutineUniformRemapTable")]
#[derive(Debug, Default)]
pub(crate) struct SubroutineUniforms {
    /// Location, number of elements and type, sorted by location.
    pub uniforms: Vec<(u32, u32, Type)>,
    pub locations: u64,
}

/// Finds all uniforms and gives their variables a location.
#[doc(alias = "link_assign_uniform_locations")]
pub(crate) fn link(
    program: &mut Program,
    explicit: Locations,
    log: &mut Log,
) -> Option<(Counts, SubroutineUniforms)> {
    let ir = &mut program.ir;
    shrink_arrays(ir);
    link_block_members(ir, VarMode::Uniform, &program.uniform_blocks);
    link_block_members(ir, VarMode::ShaderStorage, &program.storage_blocks);

    let mut counter = PartCounter::default();
    let mut parts = 0u64;
    let mut number = Number::default();
    let vars: Vec<_> = all_globals(ir)
        .filter(|&var| is_uniform(&ir[var]))
        .collect();
    for var in vars.iter().map(|&var| &ir[var]) {
        let ty = if var.is_interface_instance() {
            var.ty.without_array()
        } else {
            var.ty
        };
        parts = parts.saturating_add(counter.count(ty));
        if parts > PartCounter::MAX {
            log.error(&format!("uniform `{}' is too large\n", var.name()));
            return None;
        }
        number.is_hidden = var.data.how_declared == Declared::Hidden;
        number.bindless = var.data.bindless;
        number.in_block = var.is_in_buffer_block();
        number.in_storage_block = var.is_in_shader_storage_block();
        visit_uniform(&mut number, var);
    }
    let Number {
        counts,
        mut names,
        visible,
        hidden,
        ..
    } = number;
    let total = visible + hidden.len();
    for (name, number) in hidden.into_iter().zip(visible..) {
        names.insert(name, number);
    }
    program.num_textures = counts.samplers as u32;
    program.num_images = counts.images as u32;

    let mut fill = Fill {
        names: &names,
        uniforms: vec![None; total],
        next: OpaqueIndexes::default(),
        var: VarUse::default(),
        subroutines: Vec::new(),
        locations: explicit.count,
    };
    for &id in &vars {
        let var = &ir[id];
        fill.var = VarUse {
            in_block: var.is_in_buffer_block(),
            bindless: var.data.bindless,
            location: var
                .data
                .explicit_location
                .then_some(var.data.location as u32),
            ..VarUse::default()
        };
        visit_uniform(&mut fill, var);
        if !fill.var.in_block {
            ir[id].data.location = fill.var.first.map_or(-1, |first| first as i32);
        }
    }
    let Fill {
        uniforms,
        subroutines,
        locations,
        ..
    } = fill;
    if locations > MAX_USER_ASSIGNABLE_UNIFORM_LOCATIONS.into() {
        log.error(&format!(
            "count of uniform locations > MAX_UNIFORM_LOCATIONS({locations} > \
             {MAX_USER_ASSIGNABLE_UNIFORM_LOCATIONS})"
        ));
    }
    program.uniforms = uniforms.into_iter().flatten().collect();
    let subroutines = place_subroutines(subroutines, explicit.subroutine_end);
    for var in vars.iter().map(|&var| &ir[var]) {
        let ty = var.ty.without_array();
        if var.data.explicit_binding {
            if !var.is_in_buffer_block() && (ty.is_sampler() || ty.is_image()) {
                let mut units = Units {
                    names: &names,
                    uniforms: &program.uniforms,
                    units: if ty.is_sampler() {
                        &mut program.sampler_units
                    } else {
                        &mut program.image_units
                    },
                    binding: var.data.binding.into(),
                };
                if !var.data.bindless {
                    units.set(var.ty, var.name().to_owned());
                }
            }
        } else if (ty.is_sampler() || ty.is_image()) && !var.contains_bindless() {
            log.error(&format!(
                "explicit binding required for {} uniform `{}'\n",
                if ty.is_sampler() { "sampler" } else { "image" },
                var.name()
            ));
        }
    }
    Some((counts, subroutines))
}

/// Subroutine uniforms without an explicit location come behind those that have one.
#[doc(alias = "link_setup_uniform_remap_tables")]
fn place_subroutines(
    uniforms: Vec<(Option<u32>, u32, Type)>,
    explicit_end: u64,
) -> SubroutineUniforms {
    let mut result = SubroutineUniforms {
        uniforms: Vec::new(),
        locations: explicit_end,
    };
    for (location, elements, ty) in uniforms {
        let location = location.unwrap_or_else(|| {
            let location = result.locations as u32;
            result.locations += u64::from(elements);
            location
        });
        result.uniforms.push((location, elements, ty));
    }
    result.uniforms.sort_by_key(|&(location, ..)| location);
    result
}

/// Explicit locations of uniforms.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Locations {
    /// How many locations are taken, without subroutine uniforms.
    pub count: u64,
    /// The end of the locations of subroutine uniforms.
    pub subroutine_end: u64,
}

/// Checks that the explicit locations of uniforms do not overlap.
#[doc(alias = "check_explicit_uniform_locations")]
pub(crate) fn check_locations(ir: &Ir, log: &mut Log) -> Locations {
    let mut locations = Locations::default();
    // First and last location of each uniform. Subroutine uniforms have their own locations.
    let mut taken = [BTreeMap::new(), BTreeMap::new()];
    for var in globals(ir, VarMode::Uniform).map(|var| &ir[var]) {
        let count = u64::from(var.ty.uniform_locations());
        if !var.data.explicit_location || count == 0 {
            continue;
        }
        let first = u64::from(var.data.location as u32);
        let end = first + count;
        let is_subroutine = var.ty.without_array().is_subroutine();
        let taken = &mut taken[usize::from(is_subroutine)];
        if { taken.range(..end) }
            .next_back()
            .is_some_and(|(_, &last)| last > first)
        {
            log.error(&format!(
                "location qualifier for uniform {} overlaps previously used location\n",
                var.name()
            ));
            return Locations {
                count: 0,
                ..locations
            };
        }
        taken.insert(first, end);
        if is_subroutine {
            locations.subroutine_end = locations.subroutine_end.max(end);
        } else {
            locations.count += count;
        }
    }
    locations
}

/// Gives the elements of an array of samplers or images one unit after the other.
#[doc(alias = "link_set_uniform_initializers")]
struct Units<'a> {
    names: &'a HashMap<String, usize>,
    uniforms: &'a [Uniform],
    units: &'a mut [u8; 32],
    binding: i32,
}

impl Units<'_> {
    #[doc(alias = "set_opaque_binding")]
    fn set(&mut self, ty: Type, name: String) {
        if let Some(element) = ty.element().filter(|element| element.is_array()) {
            for i in 0..ty.length {
                self.set(element, format!("{name}[{i}]"));
            }
            return;
        }
        let Some(&id) = self.names.get(&name) else {
            return;
        };
        let uniform = &self.uniforms[id];
        let first = usize::from(uniform.opaque_index.unwrap_or(0));
        let elements = uniform.array_elements.max(1) as usize;
        for unit in self.units.iter_mut().skip(first).take(elements) {
            *unit = self.binding as u8;
            self.binding = self.binding.wrapping_add(1);
        }
    }
}
