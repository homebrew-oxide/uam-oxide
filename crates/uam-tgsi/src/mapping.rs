// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use uam_types::slots::{frag_result, varying_slot, vert_attrib};

use crate::{Interpolate, Semantic};

/// Marks a slot without a register.
const NONE: u8 = 0xff;

const NUM_VERTEX_LOCATIONS: usize = 32;
const NUM_PATCHES: i32 = 32;

/// Which register each input and output of a shader is in, and its name in TGSI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapping {
    /// The register for each slot.
    pub input_registers: Vec<u8>,
    /// The inputs in the order of their registers.
    pub inputs: Vec<MappedInput>,
    /// The register for each slot. For fragment shaders the slots of the second color for blending
    /// follow behind [`frag_result::MAX`].
    pub output_registers: Vec<u8>,
    /// The semantic and its index for each output register.
    pub outputs: Vec<(Semantic, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MappedInput {
    pub slot: i32,
    /// Not used for vertex shaders.
    pub semantic: Semantic,
    pub semantic_index: u16,
    /// The interpolation in a fragment shader, if the slot decides it and not the declaration.
    pub interpolate: Option<Interpolate>,
}

impl MappedInput {
    fn new(slot: i32) -> Self {
        let (semantic, semantic_index) = varying_semantic(slot);
        Self {
            slot,
            semantic,
            semantic_index,
            interpolate: None,
        }
    }
}

impl Mapping {
    /// The masks are the ones of `shader_info`, `dual_slots` has the inputs with two registers.
    #[doc(alias = "tgsi_translate_vertex")]
    pub fn vertex(inputs_read: u64, dual_slots: u64, outputs_written: u64) -> Self {
        let mut mapping = Self {
            input_registers: vec![NONE; vert_attrib::MAX as usize],
            output_registers: vec![NONE; varying_slot::MAX as usize],
            ..Self::default()
        };
        for slot in slots(inputs_read, vert_attrib::MAX) {
            mapping.input_registers[slot as usize] = mapping.inputs.len() as u8;
            mapping.inputs.push(MappedInput::new(slot));
            if dual_slots & (1 << slot) != 0 {
                mapping.inputs.push(MappedInput::new(slot + 1));
            }
        }
        mapping.add_outputs(outputs_written);
        mapping
    }

    /// The location of each input register of a vertex shader, for
    /// [`Params::vertex_locations`](crate::Params::vertex_locations).
    #[doc(alias = "glsl_program_vertex_get_in_locations")]
    pub fn vertex_locations(&self) -> Vec<i8> {
        let mut locations = vec![-1; NUM_VERTEX_LOCATIONS];
        for (location, input) in locations.iter_mut().zip(&self.inputs) {
            if input.slot >= vert_attrib::GENERIC0 {
                *location = (input.slot - vert_attrib::GENERIC0) as i8;
            }
        }
        locations
    }

    /// For geometry, tessellation and compute shaders.
    #[doc(alias = "tgsi_translate_generic")]
    pub fn generic(
        inputs_read: u64,
        patch_inputs_read: u32,
        outputs_written: u64,
        patch_outputs_written: u32,
    ) -> Self {
        let mut mapping = Self {
            input_registers: vec![0; varying_slot::TESS_MAX as usize],
            output_registers: vec![0; varying_slot::TESS_MAX as usize],
            ..Self::default()
        };
        let patches = |mask: u32| slots(mask.into(), NUM_PATCHES).map(|i| varying_slot::PATCH0 + i);
        for slot in slots(inputs_read, varying_slot::MAX).chain(patches(patch_inputs_read)) {
            mapping.input_registers[slot as usize] = mapping.inputs.len() as u8;
            mapping.inputs.push(MappedInput::new(slot));
        }
        mapping.add_outputs(outputs_written);
        for slot in patches(patch_outputs_written) {
            mapping.output_registers[slot as usize] = mapping.outputs.len() as u8;
            mapping.outputs.push(varying_semantic(slot));
        }
        mapping
    }

    #[doc(alias = "tgsi_translate_fragment")]
    pub fn fragment(
        inputs_read: u64,
        outputs_written: u64,
        secondary_outputs_written: u64,
    ) -> Self {
        let mut mapping = Self {
            input_registers: vec![NONE; varying_slot::MAX as usize],
            // Blending reads the output with location 0, which the shader may not have. The original
            // then finds a 0 in a table that it has not filled.
            output_registers: vec![0; 2 * frag_result::MAX as usize],
            ..Self::default()
        };
        for slot in slots(inputs_read, varying_slot::MAX) {
            mapping.input_registers[slot as usize] = mapping.inputs.len() as u8;
            mapping.inputs.push(MappedInput {
                interpolate: fragment_interpolate(slot),
                ..MappedInput::new(slot)
            });
        }

        let first = [
            (frag_result::DEPTH, Semantic::Position),
            (frag_result::STENCIL, Semantic::Stencil),
            (frag_result::SAMPLE_MASK, Semantic::SampleMask),
        ];
        let mut colors = outputs_written;
        for (slot, semantic) in first {
            if outputs_written & (1 << slot) != 0 {
                mapping.output_registers[slot as usize] = mapping.outputs.len() as u8;
                mapping.outputs.push((semantic, 0));
                colors &= !(1 << slot);
            }
        }
        for (second, written) in [colors, secondary_outputs_written].into_iter().enumerate() {
            for slot in slots(written, frag_result::MAX) {
                let index = (slot - frag_result::DATA0).max(0) as usize + second;
                let entry = second * frag_result::MAX as usize + slot as usize;
                mapping.output_registers[entry] = mapping.outputs.len() as u8;
                mapping.outputs.push((Semantic::Color, index as u16));
            }
        }
        mapping
    }

    fn add_outputs(&mut self, written: u64) {
        for slot in slots(written, varying_slot::MAX) {
            self.output_registers[slot as usize] = self.outputs.len() as u8;
            self.outputs.push(varying_semantic(slot));
        }
    }
}

fn slots(mask: u64, max: i32) -> impl Iterator<Item = i32> {
    (0..max).filter(move |slot| mask & (1 << slot) != 0)
}

fn fragment_interpolate(slot: i32) -> Option<Interpolate> {
    match slot {
        varying_slot::POS | varying_slot::PNTC => Some(Interpolate::Linear),
        varying_slot::FOGC | varying_slot::CLIP_DIST0 | varying_slot::CLIP_DIST1 => {
            Some(Interpolate::Perspective)
        }
        varying_slot::FACE
        | varying_slot::PRIMITIVE_ID
        | varying_slot::LAYER
        | varying_slot::VIEWPORT => Some(Interpolate::Constant),
        _ => None,
    }
}

/// The name and index of a varying. Slots that have no name of their own share the first generic
/// one, for example both of `gl_BoundingBox`.
#[doc(alias = "tgsi_get_gl_varying_semantic")]
pub fn varying_semantic(slot: i32) -> (Semantic, u16) {
    let index = |first: i32| (slot - first) as u16;
    match slot {
        varying_slot::PRIMITIVE_ID => (Semantic::PrimId, 0),
        varying_slot::POS => (Semantic::Position, 0),
        varying_slot::COL0 | varying_slot::COL1 => (Semantic::Color, index(varying_slot::COL0)),
        varying_slot::BFC0 | varying_slot::BFC1 => (Semantic::BColor, index(varying_slot::BFC0)),
        varying_slot::FOGC => (Semantic::Fog, 0),
        varying_slot::PSIZ => (Semantic::PSize, 0),
        varying_slot::CLIP_DIST0 | varying_slot::CLIP_DIST1 => {
            (Semantic::ClipDist, index(varying_slot::CLIP_DIST0))
        }
        varying_slot::EDGE => (Semantic::EdgeFlag, 0),
        varying_slot::CLIP_VERTEX => (Semantic::ClipVertex, 0),
        varying_slot::LAYER => (Semantic::Layer, 0),
        varying_slot::VIEWPORT => (Semantic::ViewportIndex, 0),
        varying_slot::FACE => (Semantic::Face, 0),
        varying_slot::PNTC => (Semantic::PCoord, 0),
        varying_slot::TESS_LEVEL_OUTER => (Semantic::TessOuter, 0),
        varying_slot::TESS_LEVEL_INNER => (Semantic::TessInner, 0),
        varying_slot::VIEWPORT_MASK => (Semantic::ViewportMask, 0),
        varying_slot::TEX0..=varying_slot::TEX7 => (Semantic::TexCoord, index(varying_slot::TEX0)),
        varying_slot::PATCH0.. => (Semantic::Patch, index(varying_slot::PATCH0)),
        varying_slot::VAR0.. => (Semantic::Generic, index(varying_slot::VAR0)),
        _ => (Semantic::Generic, 0),
    }
}
