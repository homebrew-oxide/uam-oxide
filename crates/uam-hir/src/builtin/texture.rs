// SPDX-License-Identifier: MIT
// Copyright © 2013 Intel Corporation

//! Functions that read textures.

use uam_ir::build::swizzle_for_size;
use uam_ir::{Inst, LodInfo, Rvalue, Texture, TextureOp};
use uam_types::{BaseType, SamplerDim, Type};

use super::Maker;
use super::available::*;

/// The last component of the coordinate divides the others.
const PROJECT: u32 = 1;
/// Has a constant offset.
const OFFSET: u32 = 2;
/// Has a parameter for the component to gather.
const COMPONENT: u32 = 4;
const OFFSET_NONCONST: u32 = 8;
/// Has four constant offsets.
const OFFSET_ARRAY: u32 = 16;

const PROJ_OFFSET: u32 = PROJECT | OFFSET;

/// Overloads that differ only in the sampler.
///
/// The samplers have their name in GLSL without `sampler`. A `g` in front stands for the three
/// types for floats, `i` for signed and `u` for unsigned numbers. A number behind a colon is the
/// size of the coordinate if it is not the smallest one that works.
struct Overloads(TextureOp, u32, Available, &'static str);

use Overloads as O;
use TextureOp::*;

const PROJ: &str = "g1D g1D:4 g2D g2D:4 g3D";
const SHADOW: &str = "1DShadow 2DShadow";
const ALL: &str = "g1D g2D g3D gCube g1DArray g2DArray gCubeArray 1DShadow 2DShadow CubeShadow \
                   1DArrayShadow 2DArrayShadow CubeArrayShadow";

#[rustfmt::skip]
const FUNCTIONS: &[(&str, &[Overloads])] = &[
    ("textureSize", &[
        O(Txs, 0, v130, "g1D g2D g3D gCube 1DShadow 2DShadow CubeShadow g1DArray g2DArray"),
        O(Txs, 0, v130, "1DArrayShadow 2DArrayShadow"),
        O(Txs, 0, texture_cube_map_array, "gCubeArray CubeArrayShadow"),
        O(Txs, 0, v130, "g2DRect 2DRectShadow"),
        O(Txs, 0, texture_buffer, "gBuffer"),
        O(Txs, 0, texture_multisample, "g2DMS"),
        O(Txs, 0, texture_multisample_array, "g2DMSArray"),
    ]),
    ("textureSamples", &[O(TextureSamples, 0, shader_samples, "g2DMS g2DMSArray")]),
    ("texture", &[
        O(Tex, 0, v130, "g1D g2D g3D gCube 1DShadow 2DShadow CubeShadow g1DArray g2DArray"),
        O(Tex, 0, texture_cube_map_array, "gCubeArray"),
        O(Tex, 0, v130, "1DArrayShadow 2DArrayShadow"),
        O(Tex, 0, texture_cube_map_array, "CubeArrayShadow"),
        O(Tex, 0, v130, "g2DRect 2DRectShadow"),
        O(Tex, 0, texture_external_es3, "ExternalOES"),
        O(Txb, 0, v130_fs_only, "g1D g2D g3D gCube 1DShadow 2DShadow CubeShadow"),
        O(Txb, 0, v130_fs_only, "g1DArray g2DArray"),
        O(Txb, 0, fs_texture_cube_map_array, "gCubeArray"),
        O(Txb, 0, v130_fs_only, "1DArrayShadow"),
    ]),
    ("textureLod", &[
        O(Txl, 0, v130, "g1D g2D g3D gCube 1DShadow 2DShadow g1DArray g2DArray"),
        O(Txl, 0, texture_cube_map_array, "gCubeArray"),
        O(Txl, 0, v130, "1DArrayShadow"),
    ]),
    ("textureOffset", &[
        O(Tex, OFFSET, v130, "g1D g2D g3D g2DRect 2DRectShadow 1DShadow 2DShadow"),
        O(Tex, OFFSET, v130, "g1DArray g2DArray 1DArrayShadow"),
        O(Tex, OFFSET, v130_desktop, "2DArrayShadow"),
        O(Txb, OFFSET, v130_fs_only, "g1D g2D g3D 1DShadow 2DShadow g1DArray g2DArray"),
        O(Txb, OFFSET, v130_fs_only, "1DArrayShadow"),
    ]),
    ("textureProj", &[
        O(Tex, PROJECT, v130, PROJ),
        O(Tex, PROJECT, v130, SHADOW),
        O(Tex, PROJECT, v130, "2DRect i2DRect"),
        O(Tex, PROJECT, texture_external_es3, "ExternalOES ExternalOES:4"),
        O(Tex, PROJECT, v130, "u2DRect g2DRect:4 2DRectShadow"),
        O(Txb, PROJECT, v130_fs_only, PROJ),
        O(Txb, PROJECT, v130_fs_only, SHADOW),
    ]),
    ("texelFetch", &[
        O(Txf, 0, v130, "g1D g2D g3D g2DRect g1DArray g2DArray"),
        O(Txf, 0, texture_buffer, "gBuffer"),
        O(TxfMs, 0, texture_multisample, "g2DMS"),
        O(TxfMs, 0, texture_multisample_array, "g2DMSArray"),
        O(Txf, 0, texture_external_es3, "ExternalOES"),
    ]),
    ("texelFetchOffset", &[O(Txf, OFFSET, v130, "g1D g2D g3D g2DRect g1DArray g2DArray")]),
    ("textureProjOffset", &[
        O(Tex, PROJ_OFFSET, v130, PROJ),
        O(Tex, PROJ_OFFSET, v130, SHADOW),
        O(Tex, PROJ_OFFSET, v130, "g2DRect g2DRect:4 2DRectShadow"),
        O(Txb, PROJ_OFFSET, v130_fs_only, PROJ),
        O(Txb, PROJ_OFFSET, v130_fs_only, SHADOW),
    ]),
    ("textureLodOffset", &[
        O(Txl, OFFSET, v130, "g1D g2D g3D 1DShadow 2DShadow g1DArray g2DArray 1DArrayShadow"),
    ]),
    ("textureProjLod", &[O(Txl, PROJECT, v130, PROJ), O(Txl, PROJECT, v130, SHADOW)]),
    ("textureProjLodOffset", &[
        O(Txl, PROJ_OFFSET, v130, PROJ),
        O(Txl, PROJ_OFFSET, v130, SHADOW),
    ]),
    ("textureGrad", &[
        O(Txd, 0, v130, "g1D g2D g3D gCube g2DRect 2DRectShadow 1DShadow 2DShadow CubeShadow"),
        O(Txd, 0, v130, "g1DArray g2DArray"),
        O(Txd, 0, texture_cube_map_array, "gCubeArray"),
        O(Txd, 0, v130, "1DArrayShadow 2DArrayShadow"),
    ]),
    ("textureGradOffset", &[
        O(Txd, OFFSET, v130, "g1D g2D g3D g2DRect 2DRectShadow 1DShadow 2DShadow"),
        O(Txd, OFFSET, v130, "g1DArray g2DArray 1DArrayShadow 2DArrayShadow"),
    ]),
    ("textureProjGrad", &[
        O(Txd, PROJECT, v130, PROJ),
        O(Txd, PROJECT, v130, "g2DRect g2DRect:4 2DRectShadow"),
        O(Txd, PROJECT, v130, SHADOW),
    ]),
    ("textureProjGradOffset", &[
        O(Txd, PROJ_OFFSET, v130, PROJ),
        O(Txd, PROJ_OFFSET, v130, "g2DRect g2DRect:4 2DRectShadow"),
        O(Txd, PROJ_OFFSET, v130, SHADOW),
    ]),
    ("textureQueryLOD", &[O(Lod, 0, texture_query_lod, ALL)]),
    ("textureQueryLod", &[O(Lod, 0, v400_fs_only, ALL)]),
    ("textureQueryLevels", &[
        O(QueryLevels, 0, texture_query_levels, "1D 2D 3D Cube 1DArray 2DArray CubeArray"),
        O(QueryLevels, 0, texture_query_levels, "1DShadow 2DShadow CubeShadow 1DArrayShadow"),
        O(QueryLevels, 0, texture_query_levels, "2DArrayShadow CubeArrayShadow"),
        O(QueryLevels, 0, texture_query_levels, "i1D i2D i3D iCube i1DArray i2DArray iCubeArray"),
        O(QueryLevels, 0, texture_query_levels, "u1D u2D u3D uCube u1DArray u2DArray uCubeArray"),
    ]),
    ("texture1D", &[O(Tex, 0, v110, "1D"), O(Txb, 0, v110_fs_only, "1D")]),
    ("texture1DArray", &[
        O(Tex, 0, texture_array, "1DArray"),
        O(Txb, 0, fs_texture_array, "1DArray"),
    ]),
    ("texture1DProj", &[
        O(Tex, PROJECT, v110, "1D 1D:4"),
        O(Txb, PROJECT, v110_fs_only, "1D 1D:4"),
    ]),
    ("texture1DLod", &[O(Txl, 0, v110_lod, "1D")]),
    ("texture1DArrayLod", &[O(Txl, 0, texture_array_lod, "1DArray")]),
    ("texture1DProjLod", &[O(Txl, PROJECT, v110_lod, "1D 1D:4")]),
    ("texture2D", &[
        O(Tex, 0, always, "2D"),
        O(Txb, 0, fs_only, "2D"),
        O(Tex, 0, texture_external, "ExternalOES"),
    ]),
    ("texture2DArray", &[
        O(Tex, 0, texture_array, "2DArray"),
        O(Txb, 0, fs_texture_array, "2DArray"),
    ]),
    ("texture2DProj", &[
        O(Tex, PROJECT, always, "2D 2D:4"),
        O(Txb, PROJECT, fs_only, "2D 2D:4"),
        O(Tex, PROJECT, texture_external, "ExternalOES ExternalOES:4"),
    ]),
    ("texture2DLod", &[O(Txl, 0, lod_exists_in_stage, "2D")]),
    ("texture2DArrayLod", &[O(Txl, 0, texture_array_lod, "2DArray")]),
    ("texture2DProjLod", &[O(Txl, PROJECT, lod_exists_in_stage, "2D 2D:4")]),
    ("texture3D", &[O(Tex, 0, tex3d, "3D"), O(Txb, 0, fs_tex3d, "3D")]),
    ("texture3DProj", &[O(Tex, PROJECT, tex3d, "3D"), O(Txb, PROJECT, fs_tex3d, "3D")]),
    ("texture3DLod", &[O(Txl, 0, tex3d_lod, "3D")]),
    ("texture3DProjLod", &[O(Txl, PROJECT, tex3d_lod, "3D")]),
    ("textureCube", &[O(Tex, 0, always, "Cube"), O(Txb, 0, fs_only, "Cube")]),
    ("textureCubeLod", &[O(Txl, 0, lod_exists_in_stage, "Cube")]),
    ("texture2DRect", &[O(Tex, 0, texture_rectangle, "2DRect")]),
    ("texture2DRectProj", &[O(Tex, PROJECT, texture_rectangle, "2DRect 2DRect:4")]),
    ("shadow1D", &[O(Tex, 0, v110, "1DShadow"), O(Txb, 0, v110_fs_only, "1DShadow")]),
    ("shadow1DArray", &[
        O(Tex, 0, texture_array, "1DArrayShadow"),
        O(Txb, 0, fs_texture_array, "1DArrayShadow"),
    ]),
    ("shadow2D", &[O(Tex, 0, v110, "2DShadow"), O(Txb, 0, v110_fs_only, "2DShadow")]),
    ("shadow2DArray", &[
        O(Tex, 0, texture_array, "2DArrayShadow"),
        O(Txb, 0, fs_texture_array, "2DArrayShadow"),
    ]),
    ("shadow1DProj", &[
        O(Tex, PROJECT, v110, "1DShadow"),
        O(Txb, PROJECT, v110_fs_only, "1DShadow"),
    ]),
    ("shadow2DProj", &[
        O(Tex, PROJECT, v110, "2DShadow"),
        O(Txb, PROJECT, v110_fs_only, "2DShadow"),
    ]),
    ("shadow1DLod", &[O(Txl, 0, v110_lod, "1DShadow")]),
    ("shadow2DLod", &[O(Txl, 0, v110_lod, "2DShadow")]),
    ("shadow1DArrayLod", &[O(Txl, 0, texture_array_lod, "1DArrayShadow")]),
    ("shadow1DProjLod", &[O(Txl, PROJECT, v110_lod, "1DShadow")]),
    ("shadow2DProjLod", &[O(Txl, PROJECT, v110_lod, "2DShadow")]),
    ("shadow2DRect", &[O(Tex, 0, texture_rectangle, "2DRectShadow")]),
    ("shadow2DRectProj", &[O(Tex, PROJECT, texture_rectangle, "2DRectShadow")]),
    ("texture1DGradARB", &[O(Txd, 0, shader_texture_lod, "1D")]),
    ("texture1DProjGradARB", &[O(Txd, PROJECT, shader_texture_lod, "1D 1D:4")]),
    ("texture2DGradARB", &[O(Txd, 0, shader_texture_lod, "2D")]),
    ("texture2DProjGradARB", &[O(Txd, PROJECT, shader_texture_lod, "2D 2D:4")]),
    ("texture3DGradARB", &[O(Txd, 0, shader_texture_lod, "3D")]),
    ("texture3DProjGradARB", &[O(Txd, PROJECT, shader_texture_lod, "3D")]),
    ("textureCubeGradARB", &[O(Txd, 0, shader_texture_lod, "Cube")]),
    ("shadow1DGradARB", &[O(Txd, 0, shader_texture_lod, "1DShadow")]),
    ("shadow1DProjGradARB", &[O(Txd, PROJECT, shader_texture_lod, "1DShadow")]),
    ("shadow2DGradARB", &[O(Txd, 0, shader_texture_lod, "2DShadow")]),
    ("shadow2DProjGradARB", &[O(Txd, PROJECT, shader_texture_lod, "2DShadow")]),
    ("texture2DRectGradARB", &[O(Txd, 0, shader_texture_lod_and_rect, "2DRect")]),
    ("texture2DRectProjGradARB", &[
        O(Txd, PROJECT, shader_texture_lod_and_rect, "2DRect 2DRect:4"),
    ]),
    ("shadow2DRectGradARB", &[O(Txd, 0, shader_texture_lod_and_rect, "2DRectShadow")]),
    ("shadow2DRectProjGradARB", &[
        O(Txd, PROJECT, shader_texture_lod_and_rect, "2DRectShadow"),
    ]),
    ("texture4", &[O(Tg4, 0, texture_texture4, "2D")]),
    ("textureGather", &[
        O(Tg4, 0, texture_gather_or_es31, "g2D"),
        O(Tg4, 0, gpu_shader5, "g2DRect"),
        O(Tg4, 0, texture_gather_or_es31, "g2DArray gCube"),
        O(Tg4, 0, texture_gather_cube_map_array, "gCubeArray"),
        O(Tg4, COMPONENT, gpu_shader5_or_es31, "g2D"),
        O(Tg4, COMPONENT, gpu_shader5, "g2DRect"),
        O(Tg4, COMPONENT, gpu_shader5_or_es31, "g2DArray gCube"),
        O(Tg4, COMPONENT, gpu_shader5_or_cube_map_array, "gCubeArray"),
        O(Tg4, 0, gpu_shader5_or_es31, "2DShadow 2DArrayShadow CubeShadow"),
        O(Tg4, 0, gpu_shader5_or_cube_map_array, "CubeArrayShadow"),
        O(Tg4, 0, gpu_shader5, "2DRectShadow"),
    ]),
    ("textureGatherOffset", &[
        O(Tg4, OFFSET, texture_gather_only_or_es31, "g2D g2DArray"),
        O(Tg4, OFFSET | COMPONENT, es31_not_gs5, "g2D g2DArray"),
        O(Tg4, OFFSET_NONCONST, gpu_shader5_es, "g2D g2DArray"),
        O(Tg4, OFFSET_NONCONST, gpu_shader5, "g2DRect"),
        O(Tg4, OFFSET_NONCONST | COMPONENT, gpu_shader5_es, "g2D g2DArray"),
        O(Tg4, OFFSET_NONCONST | COMPONENT, gpu_shader5, "g2DRect"),
        O(Tg4, OFFSET_NONCONST, gpu_shader5_es, "2DShadow 2DArrayShadow"),
        O(Tg4, OFFSET_NONCONST, gpu_shader5, "2DRectShadow"),
        O(Tg4, OFFSET, es31_not_gs5, "2DShadow 2DArrayShadow"),
    ]),
    ("textureGatherOffsets", &[
        O(Tg4, OFFSET_ARRAY, gpu_shader5_es, "g2D"),
        O(Tg4, OFFSET_ARRAY | COMPONENT, gpu_shader5_es, "g2D"),
        O(Tg4, OFFSET_ARRAY, gpu_shader5_es, "g2DArray"),
        O(Tg4, OFFSET_ARRAY | COMPONENT, gpu_shader5_es, "g2DArray"),
        O(Tg4, OFFSET_ARRAY, gpu_shader5, "g2DRect"),
        O(Tg4, OFFSET_ARRAY | COMPONENT, gpu_shader5, "g2DRect"),
        O(Tg4, OFFSET_ARRAY, gpu_shader5_es, "2DShadow 2DArrayShadow"),
        O(Tg4, OFFSET_ARRAY, gpu_shader5, "2DRectShadow"),
    ]),
];

fn vector(base: BaseType, components: u32) -> Type {
    Type::instance(base, components, 1, 0, false)
}

/// The sampler type for a name in the table, without prefix and size.
fn sampler(name: &str, sampled: BaseType) -> Type {
    let (name, shadow) = match name.strip_suffix("Shadow") {
        Some(name) => (name, true),
        None => (name, false),
    };
    let (name, array) = match name.strip_suffix("Array") {
        Some(name) => (name, true),
        None => (name, false),
    };
    let dim = match name {
        "1D" => SamplerDim::D1,
        "2D" => SamplerDim::D2,
        "3D" => SamplerDim::D3,
        "Cube" => SamplerDim::Cube,
        "2DRect" => SamplerDim::Rect,
        "Buffer" => SamplerDim::Buf,
        "2DMS" => SamplerDim::Ms,
        "ExternalOES" => SamplerDim::External,
        _ => unreachable!("sampler{name}"),
    };
    Type::sampler_instance(dim, shadow, array, sampled)
}

fn has_lod(sampler: Type) -> bool {
    !matches!(
        sampler.sampler_dim,
        SamplerDim::Rect | SamplerDim::Buf | SamplerDim::Ms
    )
}

impl Maker<'_> {
    /// Adds the signatures of a function that reads textures. Returns `false` if there is none with
    /// this name.
    pub(super) fn texture(&mut self, name: &str) -> bool {
        let Some((_, overloads)) = FUNCTIONS.iter().find(|(function, _)| *function == name) else {
            return false;
        };
        // The old functions give a color for the result of a comparison.
        let shadow_is_color = name.starts_with("shadow");
        for overloads in *overloads {
            for sampler in overloads.3.split(' ') {
                let (sampler, size) = match sampler.split_once(':') {
                    Some((sampler, size)) => (sampler, size.parse().ok()),
                    None => (sampler, None),
                };
                let (sampler, sampled): (_, &[_]) = match sampler.as_bytes()[0] {
                    b'g' => (
                        &sampler[1..],
                        &[BaseType::Float, BaseType::Int, BaseType::Uint],
                    ),
                    b'i' => (&sampler[1..], &[BaseType::Int]),
                    b'u' => (&sampler[1..], &[BaseType::Uint]),
                    _ => (sampler, &[BaseType::Float]),
                };
                for &sampled in sampled {
                    let sampler = self::sampler(sampler, sampled);
                    self.texture_overload(overloads, sampler, size, shadow_is_color);
                }
            }
        }
        true
    }

    fn texture_overload(
        &mut self,
        &Overloads(op, flags, available, _): &Overloads,
        sampler: Type,
        size: Option<u32>,
        shadow_is_color: bool,
    ) {
        let coordinates = sampler.coordinate_components();
        let shadow = sampler.sampler_shadow;
        // The comparison value goes into the coordinate as long as there is room.
        let shadow_in_coordinate = shadow && op != Tg4 && coordinates < 4;
        let array = u32::from(sampler.sampler_array);

        let ty = match op {
            Txs if sampler.sampler_dim == SamplerDim::Cube => vector(BaseType::Int, 2 + array),
            Txs => vector(BaseType::Int, coordinates),
            Lod => Type::VEC2,
            QueryLevels | TextureSamples => Type::INT,
            _ if shadow && op != Tg4 && !shadow_is_color => Type::FLOAT,
            _ => vector(sampler.sampled, 4),
        };
        let sig = self.signature(available, ty, &[(sampler, "sampler")]);
        let mut texture = Texture {
            op,
            ty,
            sampler: self.ir.deref(self.ir[sig].parameters[0]).into(),
            coordinate: None,
            projector: None,
            shadow_comparator: None,
            offset: None,
            lod_info: LodInfo::None,
        };
        let mut parameter = |ty, name: &str| Rvalue::from(self.parameter(sig, ty, name));
        match op {
            Txs => {
                texture.lod_info = LodInfo::Lod(if has_lod(sampler) {
                    parameter(Type::INT, "lod")
                } else {
                    0u32.into()
                });
            }
            QueryLevels | TextureSamples => {}
            Lod => {
                let ty = vector(BaseType::Float, coordinates - array);
                texture.coordinate = Some(parameter(ty, "coord"));
            }
            Txf | TxfMs => {
                texture.coordinate = Some(parameter(vector(BaseType::Int, coordinates), "P"));
                texture.lod_info = LodInfo::Lod(if op == TxfMs {
                    parameter(Type::INT, "sample")
                } else if has_lod(sampler) {
                    parameter(Type::INT, "lod")
                } else {
                    0u32.into()
                });
            }
            _ => {
                let mut smallest = coordinates;
                if shadow_in_coordinate {
                    smallest = coordinates.max(2) + 1;
                }
                if flags & PROJECT != 0 {
                    smallest += 1;
                }
                let size = size.unwrap_or(smallest);
                let p = parameter(vector(BaseType::Float, size), "P");
                let component = |i: u32| Rvalue::swizzle(p.clone(), [i as u8, 0, 0, 0], 1);
                texture.coordinate = Some(if size == coordinates {
                    p.clone()
                } else {
                    swizzle_for_size(p.clone(), coordinates)
                });
                if flags & PROJECT != 0 {
                    texture.projector = Some(component(size - 1));
                }
                if shadow {
                    texture.shadow_comparator = Some(if op == Tg4 {
                        parameter(Type::FLOAT, "refz")
                    } else if shadow_in_coordinate {
                        component(coordinates.max(2))
                    } else {
                        parameter(Type::FLOAT, "compare")
                    });
                }
            }
        }
        if op == Txl {
            texture.lod_info = LodInfo::Lod(parameter(Type::FLOAT, "lod"));
        } else if op == Txd {
            let ty = vector(BaseType::Float, coordinates - array);
            texture.lod_info = LodInfo::Grad(parameter(ty, "dPdx"), parameter(ty, "dPdy"));
        }
        if flags & (OFFSET | OFFSET_NONCONST) != 0 {
            let name = if flags & OFFSET != 0 {
                "const offset"
            } else {
                "offset"
            };
            texture.offset = Some(parameter(vector(BaseType::Int, coordinates - array), name));
        }
        if flags & OFFSET_ARRAY != 0 {
            texture.offset = Some(parameter(Type::array(Type::IVEC2, 4), "const offsets"));
        }
        if op == Tg4 {
            texture.lod_info = LodInfo::Lod(if flags & COMPONENT != 0 {
                parameter(Type::INT, "const comp")
            } else {
                0.into()
            });
        } else if op == Txb {
            texture.lod_info = LodInfo::Lod(parameter(Type::FLOAT, "bias"));
        }
        let value = Rvalue::Texture(Box::new(texture));
        self.body(sig).emit(Inst::Return(Some(value)));
    }
}
