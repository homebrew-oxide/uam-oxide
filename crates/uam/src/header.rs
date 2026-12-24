// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

use uam_nv50::ProgInfo;
use uam_tgsi::{Primitive, Semantic};
use uam_types::Stage;

/// The size of [`shader_program_header`].
pub const SIZE: usize = 80;

const VERSION: u32 = 3;

/// The numbers of single inputs and outputs. An address in the space for inputs and outputs
/// divided by 4 is such a number, except for the tessellation levels, which start behind 4 bits
/// that stay free.
mod attribute {
    pub const TESS_LEVELS: std::ops::RangeInclusive<u8> = 0..=5;
    pub const TESS_LEVEL_BASE: u32 = 4;
    pub const PRIMITIVE_ID: u8 = 24;
    pub const LAYER: u8 = 25;
    pub const POSITION_X: u8 = 28;
    pub const POSITION_Y: u8 = 29;
    pub const POSITION_W: u8 = 31;
    pub const GENERIC: u8 = 32;
    pub const FRONT_DIFFUSE: u8 = 160;
    pub const BACK_DIFFUSE: u8 = 168;
    pub const CLIP_DISTANCE: u8 = 176;
    pub const TESS_COORD_U: u8 = 188;
    pub const TESS_COORD_V: u8 = 189;
    pub const INSTANCE_ID: u8 = 190;
    pub const VERTEX_ID: u8 = 191;
    pub const TEX_COORD: u8 = 192;
    pub const VIEWPORT_MASK: u8 = 232;
}

/// The bits at which the maps start.
mod map {
    pub const INPUTS: u32 = 160;
    pub const VTG_OUTPUTS: u32 = 400;
    pub const PIXEL_GENERIC: u32 = 192;
    pub const PIXEL_COLOR: u32 = 448;
    pub const PIXEL_SYSTEM_VALUES_C: u32 = 464;
    pub const PIXEL_TEX_COORD: u32 = 480;
    pub const PIXEL_TARGETS: u32 = 576;
    pub const PIXEL_SAMPLE_MASK: u32 = 608;
    pub const PIXEL_DEPTH: u32 = 609;
}

/// How a fragment shader reads an input.
#[doc(alias = "NvPixelImap")]
#[derive(Clone, Copy)]
enum PixelInput {
    Constant = 1,
    Perspective = 2,
    ScreenLinear = 3,
}

struct Header {
    words: [u32; SIZE / 4],
    /// The lowest and the highest output that the shader reads back.
    store_request: (u8, u8),
}

impl Header {
    /// Sets bits that are still 0. All fields stay inside of one word.
    fn set(&mut self, bit: u32, value: u32) {
        self.words[bit as usize / 32] |= value << (bit % 32);
    }

    #[doc(alias = "UpdateStoreReqRange")]
    fn read_back(&mut self, attribute: u8) {
        self.store_request.0 = self.store_request.0.min(attribute);
        self.store_request.1 = self.store_request.1.max(attribute);
    }

    /// Marks an input or output of a stage in front of the fragment shader.
    #[doc(alias = "SetVtgImap")]
    #[doc(alias = "SetVtgOmap")]
    fn set_vtg(&mut self, map: u32, attribute: u8) {
        let bit = match attribute {
            a if attribute::TESS_LEVELS.contains(&a) => u32::from(a) + attribute::TESS_LEVEL_BASE,
            attribute::PRIMITIVE_ID..attribute::VIEWPORT_MASK => attribute.into(),
            attribute::VIEWPORT_MASK if map == map::VTG_OUTPUTS => attribute.into(),
            _ => return,
        };
        self.set(map + bit, 1);
    }

    #[doc(alias = "SetPsImap")]
    fn set_pixel(&mut self, attribute: u8, input: PixelInput) {
        let (map, first) = match attribute {
            attribute::GENERIC..attribute::FRONT_DIFFUSE => {
                (map::PIXEL_GENERIC, attribute::GENERIC)
            }
            attribute::FRONT_DIFFUSE..attribute::BACK_DIFFUSE => {
                (map::PIXEL_COLOR, attribute::FRONT_DIFFUSE)
            }
            attribute::TEX_COORD..attribute::VIEWPORT_MASK => {
                (map::PIXEL_TEX_COORD, attribute::TEX_COORD)
            }
            attribute::CLIP_DISTANCE..=attribute::VERTEX_ID => {
                let bit = u32::from(attribute - attribute::CLIP_DISTANCE);
                return self.set(map::PIXEL_SYSTEM_VALUES_C + bit, 1);
            }
            a if a < attribute::GENERIC => return self.set_vtg(map::INPUTS, a),
            _ => return,
        };
        self.set(map + 2 * u32::from(attribute - first), input as u32);
    }

    fn vertex_tessellation_geometry(&mut self, info: &ProgInfo) {
        match info.stage {
            Stage::TessCtrl => {
                // The tessellation levels are always there.
                let patch_attributes = match u32::from(info.num_patch_constants) {
                    0 => 6,
                    count => 8 + 4 * count,
                };
                self.set(32 + 24, patch_attributes & 0xff);
                self.set(64 + 24, info.tess.output_patch_size.into());
                self.set(96 + 28, patch_attributes & 0xf);
                self.set(128 + 20, (patch_attributes >> 4) & 0xf);
            }
            Stage::Geometry => {
                let (topology, streams) = match info.geometry.output_prim {
                    Some(Primitive::LineStrip) => (6, 1),
                    Some(Primitive::TriangleStrip) => (7, 1),
                    _ => (1, 0xf),
                };
                self.set(28, streams);
                self.set(64 + 24, info.geometry.instance_count.min(32));
                self.set(96 + 24, topology);
                self.set(128, info.geometry.max_vertices.clamp(1, 1024));
            }
            _ => {}
        }
        for input in info.inputs.iter().filter(|i| !i.patch) {
            for c in (0..4).filter(|c| input.mask & (1 << c) != 0) {
                self.set_vtg(map::INPUTS, input.slot[c]);
            }
        }
        for value in &info.sys_vals {
            match value.semantic {
                Semantic::PrimId => self.set_vtg(map::INPUTS, attribute::PRIMITIVE_ID),
                Semantic::InstanceId => self.set_vtg(map::INPUTS, attribute::INSTANCE_ID),
                Semantic::VertexId => self.set_vtg(map::INPUTS, attribute::VERTEX_ID),
                Semantic::TessCoord => {
                    for attribute in [attribute::TESS_COORD_U, attribute::TESS_COORD_V] {
                        self.set_vtg(map::VTG_OUTPUTS, attribute);
                        self.read_back(attribute);
                    }
                }
                _ => {}
            }
        }
        for output in info.outputs.iter().filter(|o| !o.patch) {
            for c in (0..4).filter(|c| output.mask & (1 << c) != 0) {
                self.set_vtg(map::VTG_OUTPUTS, output.slot[c]);
                if output.oread {
                    self.read_back(output.slot[c]);
                }
            }
        }
    }

    fn fragment(&mut self, info: &ProgInfo) {
        let prop = &info.fragment;
        self.set(14, (!prop.separate_frag_data).into());
        self.set(15, prop.uses_discard.into());
        for input in &info.inputs {
            let kind = if input.linear {
                PixelInput::ScreenLinear
            } else if input.flat {
                PixelInput::Constant
            } else {
                PixelInput::Perspective
            };
            for c in (0..4).filter(|c| input.mask & (1 << c) != 0) {
                self.set_pixel(input.slot[c], kind);
            }
        }
        if prop.reads_framebuffer {
            self.set_vtg(map::INPUTS, attribute::LAYER);
        }
        if prop.reads_framebuffer || prop.reads_sample_locations {
            self.set_vtg(map::INPUTS, attribute::POSITION_X);
            self.set_vtg(map::INPUTS, attribute::POSITION_Y);
        }
        self.set_vtg(map::INPUTS, attribute::POSITION_W);

        let is_color = |o: &&uam_nv50::Varying| o.semantic == Semantic::Color;
        for output in info.outputs.iter().filter(is_color) {
            let target = u32::from(output.semantic_index & 7);
            self.set(map::PIXEL_TARGETS + 4 * target, 0xf);
        }
        // Without any output the GPU would not run the shader.
        if prop.num_colour_results == 0 && !prop.writes_depth {
            self.set(map::PIXEL_TARGETS, 0xf);
        }
        let writes_mask = usize::from(info.io.sample_mask) < info.outputs.len();
        self.set(map::PIXEL_SAMPLE_MASK, writes_mask.into());
        self.set(map::PIXEL_DEPTH, prop.writes_depth.into());
    }
}

/// The header that the GPU reads in front of the code of a graphics shader, see the
/// [description](https://nvidia.github.io/open-gpu-doc/Shader-Program-Header/Shader-Program-Header.html)
/// by NVIDIA.
#[doc(alias = "NvShaderHeader")]
pub fn shader_program_header(info: &ProgInfo, local_memory: u32) -> [u8; SIZE] {
    let (header_type, shader_type) = match info.stage {
        Stage::Fragment => (2, 5),
        Stage::TessCtrl => (1, 2),
        Stage::TessEval => (1, 3),
        Stage::Geometry => (1, 4),
        Stage::Vertex | Stage::Compute => (1, 1),
    };
    let mut header = Header {
        words: [0; SIZE / 4],
        store_request: (0xff, 0),
    };
    header.set(0, header_type);
    header.set(5, VERSION);
    header.set(10, shader_type);
    header.set(16, (info.io.global_access & 2 != 0).into());
    header.set(17, VERSION);
    let uses_memory = info.io.global_access != 0 || info.bin.tls_space != 0;
    header.set(26, uses_memory.into());
    header.set(27, info.io.fp64.into());
    header.set(32, local_memory & 0xff_ffff);
    if info.stage == Stage::Fragment {
        header.fragment(info);
    } else {
        header.vertex_tessellation_geometry(info);
    }
    let (first, last) = header.store_request;
    header.set(128 + 12, first.into());
    header.set(128 + 24, last.into());

    let mut bytes = [0; SIZE];
    for (bytes, word) in bytes.as_chunks_mut().0.iter_mut().zip(header.words) {
        *bytes = word.to_le_bytes();
    }
    bytes
}
