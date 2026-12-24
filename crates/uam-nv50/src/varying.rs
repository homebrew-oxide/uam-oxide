// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use uam_tgsi::Semantic;
use uam_types::Stage;

use crate::{ProgInfo, Varying};

/// Addresses in the space for inputs and outputs.
#[doc(alias = "NvAttrib")]
mod attribute {
    pub const TESS_OUTER: u32 = 0x000;
    pub const TESS_INNER: u32 = 0x010;
    pub const PATCH: u32 = 0x020;
    pub const PRIMITIVE_ID: u32 = 0x060;
    pub const LAYER: u32 = 0x064;
    pub const VIEWPORT: u32 = 0x068;
    pub const POINT_SIZE: u32 = 0x06c;
    pub const POSITION: u32 = 0x070;
    pub const GENERIC: u32 = 0x080;
    pub const FRONT_COLOR: u32 = 0x280;
    pub const BACK_COLOR: u32 = 0x2a0;
    pub const CLIP_DISTANCE: u32 = 0x2c0;
    pub const POINT_COORD: u32 = 0x2e0;
    pub const FOG: u32 = 0x2e8;
    pub const TESS_COORD: u32 = 0x2f0;
    pub const INSTANCE_ID: u32 = 0x2f8;
    pub const VERTEX_ID: u32 = 0x2fc;
    pub const TEX_COORD: u32 = 0x300;
    pub const VIEWPORT_MASK: u32 = 0x3a0;
}

impl ProgInfo {
    /// Gives each input and output its place.
    #[doc(alias = "nvc0_program_assign_varying_slots")]
    pub fn assign_slots(&mut self) {
        if self.stage == Stage::Vertex {
            self.assign_vertex_inputs();
        } else {
            for input in &mut self.inputs {
                assign(input, input_address(input));
            }
        }
        if self.stage == Stage::Fragment {
            self.assign_fragment_outputs();
        } else {
            for output in &mut self.outputs {
                assign(output, output_address(output));
            }
        }
    }

    fn assign_vertex_inputs(&mut self) {
        for input in &mut self.inputs {
            if matches!(input.semantic, Semantic::InstanceId | Semantic::VertexId) {
                input.mask = 1;
                input.slot[0] = (input_address(input) / 4) as u8;
                continue;
            }
            let location = self.vertex_locations.get(usize::from(input.semantic_index));
            if let Some(location) = location.and_then(|&location| u32::try_from(location).ok()) {
                assign(input, attribute::GENERIC + 0x10 * location);
            }
        }
    }

    /// The outputs are in registers that follow each other: all colors that are written, the
    /// sample mask and the depth.
    fn assign_fragment_outputs(&mut self) {
        let is_color = |output: &&mut Varying| output.semantic == Semantic::Color;
        let mut written = [false; 8];
        for output in self.outputs.iter_mut().filter(is_color) {
            written[usize::from(output.semantic_index & 7)] = true;
        }
        for output in self.outputs.iter_mut().filter(is_color) {
            let index = usize::from(output.semantic_index & 7);
            let in_front = written[..index].iter().filter(|&&written| written).count();
            output.slot = std::array::from_fn(|c| (in_front * 4 + c) as u8);
        }
        let count = (self.fragment.num_colour_results * 4) as u8;
        // The register for the sample mask is there even if the shader does not write it.
        if let Some(mask) = self.outputs.get_mut(usize::from(self.io.sample_mask)) {
            mask.slot[0] = count;
        }
        if let Some(depth) = self.outputs.get_mut(usize::from(self.io.frag_depth)) {
            depth.slot[2] = count.wrapping_add(1);
        }
    }
}

fn assign(varying: &mut Varying, address: u32) {
    varying.slot = std::array::from_fn(|c| (address.wrapping_add(4 * c as u32) / 4) as u8);
}

#[doc(alias = "nvc0_shader_input_address")]
fn input_address(varying: &Varying) -> u32 {
    match varying.semantic {
        Semantic::PCoord => attribute::POINT_COORD,
        Semantic::TessCoord => attribute::TESS_COORD,
        Semantic::InstanceId => attribute::INSTANCE_ID,
        Semantic::VertexId => attribute::VERTEX_ID,
        _ => address(varying),
    }
}

#[doc(alias = "nvc0_shader_output_address")]
fn output_address(varying: &Varying) -> u32 {
    match varying.semantic {
        Semantic::ViewportMask => attribute::VIEWPORT_MASK,
        _ => address(varying),
    }
}

fn address(varying: &Varying) -> u32 {
    let index = u32::from(varying.semantic_index);
    match varying.semantic {
        Semantic::TessOuter => attribute::TESS_OUTER + 4 * index,
        Semantic::TessInner => attribute::TESS_INNER + 4 * index,
        Semantic::Patch => attribute::PATCH + 0x10 * index,
        Semantic::PrimId => attribute::PRIMITIVE_ID,
        Semantic::Layer => attribute::LAYER,
        Semantic::ViewportIndex => attribute::VIEWPORT,
        Semantic::PSize => attribute::POINT_SIZE,
        Semantic::Position => attribute::POSITION,
        Semantic::Generic => attribute::GENERIC + 0x10 * index,
        Semantic::Fog => attribute::FOG,
        Semantic::Color => attribute::FRONT_COLOR + 0x10 * index,
        Semantic::BColor => attribute::BACK_COLOR + 0x10 * index,
        // TGSI has two vectors instead of eight numbers.
        Semantic::ClipDist => attribute::CLIP_DISTANCE + 0x10 * index,
        Semantic::ClipVertex => attribute::GENERIC + 0x10 * 31,
        Semantic::TexCoord => attribute::TEX_COORD + 0x10 * index,
        _ => !0,
    }
}
