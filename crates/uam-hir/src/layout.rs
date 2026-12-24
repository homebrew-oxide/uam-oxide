// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation
// Copyright © 2013 Intel Corporation

//! Layouts of whole shaders, such as `layout(triangles) in;`.

use std::rc::Rc;

use uam_ast::{Extension, Flags, LayoutExpr, Loc};
use uam_ir::{Constant, Declared, Inst, List, Shader, StageInfo, VarId, VarMode};
use uam_types::{Stage, TessSpacing, Type, context};

use crate::Hir;
use crate::declaration::vertices_per_primitive;

/// A primitive that the shader does not name.
#[doc(alias = "PRIM_UNKNOWN")]
const UNKNOWN_PRIMITIVE: i32 = 0x10;

impl Hir<'_> {
    /// Gives all inputs or outputs without a size one. `describe` tells what asks for it.
    fn size_arrays(
        &mut self,
        list: List,
        loc: Loc,
        vertices: u32,
        is_affected: impl Fn(&Self, VarId) -> bool,
        describe: &str,
        kind: &str,
    ) {
        for node in self.ir.nodes(list) {
            let Inst::Variable(var) = self.ir[node] else {
                continue;
            };
            let ty = self.ir[var].ty;
            let Some(element) = ty.element().filter(|_| ty.is_unsized_array()) else {
                continue;
            };
            if !is_affected(self, var) {
                continue;
            }
            let highest = self.ir[var].data.max_array_access;
            if highest >= vertices as i32 {
                let name = self.ir[var].name();
                self.error(
                    loc,
                    format_args!(
                        "{describe}, but an access to element {highest} of {kind} `{name}' \
                         already exists"
                    ),
                );
            } else {
                self.ir[var].ty = Type::array(element, vertices);
            }
        }
    }

    #[doc(alias = "ast_tcs_output_layout")]
    pub(crate) fn tess_ctrl_output_layout(&mut self, to: List, loc: Loc) {
        // The original crashes if there is only another qualifier, such as `xfb_buffer`.
        let Some(vertices) = self.state.out_qualifier.vertices.clone() else {
            return;
        };
        let Some(vertices) = self.layout_constant("vertices", Some(&vertices), false) else {
            return;
        };
        let describe =
            format!("this tessellation control shader output layout specifies {vertices} vertices");
        let earlier = self.state.tcs_output_size;
        if earlier != 0 && earlier != vertices {
            self.error(
                loc,
                format_args!("{describe}, but a previous output is declared with size {earlier}"),
            );
            return;
        }
        self.state.tcs_output_vertices_specified = true;
        let is_affected = |hir: &Self, var: VarId| {
            let data = &hir.ir[var].data;
            data.mode == VarMode::ShaderOut && !data.patch
        };
        self.size_arrays(to, loc, vertices, is_affected, &describe, "output");
    }

    #[doc(alias = "ast_gs_input_layout")]
    pub(crate) fn geometry_input_layout(&mut self, to: List, loc: Loc, primitive: u32) {
        let vertices = vertices_per_primitive(primitive);
        let earlier = self.state.gs_input_size;
        if earlier != 0 && earlier != vertices {
            self.error(
                loc,
                format_args!(
                    "this geometry shader input layout implies {vertices} vertices per primitive, \
                     but a previous input is declared with size {earlier}"
                ),
            );
            return;
        }
        self.state.gs_input_prim_type_specified = true;
        let describe = format!("this geometry shader input layout implies {vertices} vertices");
        let is_affected = |hir: &Self, var: VarId| hir.ir[var].data.mode == VarMode::ShaderIn;
        self.size_arrays(to, loc, vertices, is_affected, &describe, "input");
    }

    #[doc(alias = "ast_cs_input_layout")]
    pub(crate) fn compute_input_layout(
        &mut self,
        to: List,
        loc: Loc,
        layout: &[Option<Rc<LayoutExpr>>; 3],
    ) {
        let mut size = [1; 3];
        let mut invocations = 1;
        for (i, axis) in ['x', 'y', 'z'].into_iter().enumerate() {
            if let Some(value) = &layout[i] {
                let name = format!("invalid local_size_{axis}");
                let Some(value) = self.layout_constant(&name, Some(value), false) else {
                    return;
                };
                size[i] = value;
            }
            let limit = context::MAX_COMPUTE_WORK_GROUP_SIZE[i];
            if size[i] > limit {
                self.error(
                    loc,
                    format_args!("local_size_{axis} exceeds MAX_COMPUTE_WORK_GROUP_SIZE ({limit})"),
                );
                break;
            }
            invocations *= size[i];
            let limit = context::MAX_COMPUTE_WORK_GROUP_INVOCATIONS;
            if invocations > limit {
                self.error(
                    loc,
                    format_args!(
                        "product of local_sizes exceeds MAX_COMPUTE_WORK_GROUP_INVOCATIONS \
                         ({limit})"
                    ),
                );
                break;
            }
        }
        if self.state.cs_input_local_size_specified && self.state.cs_input_local_size != size {
            self.error(
                loc,
                "compute shader input layout does not match previous declaration",
            );
            return;
        }
        if self.state.cs_input_local_size_variable_specified {
            self.error(
                loc,
                "compute shader can't include both a variable and a fixed local group size",
            );
            return;
        }
        self.state.cs_input_local_size_specified = true;
        self.state.cs_input_local_size = size;

        let mut value = Constant::zero(Type::UVEC3);
        for (i, &size) in size.iter().enumerate() {
            value.set_u32(i, size);
        }
        let name = "gl_WorkGroupSize";
        let id = self.ir.new_var(Type::UVEC3, name, VarMode::Auto);
        let var = &mut self.ir[id];
        var.data.how_declared = Declared::Implicitly;
        var.data.read_only = true;
        var.data.has_initializer = true;
        var.constant_value = Some(value.clone());
        var.constant_initializer = Some(value);
        self.ir.declare(to, id);
        self.symbols.add_variable(name, id);
    }

    /// Gives the shader everything that its layout qualifiers say.
    #[doc(alias = "set_shader_inout_layout")]
    pub(crate) fn shader(&mut self) -> Shader {
        let mut shader = Shader::new(self.state.stage, Default::default());
        for (i, stride) in self
            .state
            .out_qualifier
            .out_xfb_stride
            .clone()
            .iter()
            .enumerate()
        {
            if stride.is_some()
                && let Some(stride) = self.layout_constant("xfb_stride", stride.as_deref(), true)
            {
                shader.transform_feedback_buffer_stride[i] = stride;
            }
        }
        shader.info = self.stage_info();
        let state = &*self.state;
        shader.version = state.language_version;
        shader.is_es = state.es_shader;
        shader.redeclares_gl_fragcoord = state.fs_redeclares_gl_fragcoord;
        shader.uses_gl_fragcoord = state.fs_uses_gl_fragcoord;
        shader.pixel_center_integer = state.fs_pixel_center_integer;
        shader.origin_upper_left = state.fs_origin_upper_left;
        shader.arb_fragment_coord_conventions_enable =
            state.stage == Stage::Fragment && state.has(Extension::ARB_fragment_coord_conventions);
        shader.early_fragment_tests = state.fs_early_fragment_tests;
        shader.inner_coverage = state.fs_inner_coverage;
        shader.post_depth_coverage = state.fs_post_depth_coverage;
        shader.pixel_interlock_ordered = state.fs_pixel_interlock_ordered;
        shader.pixel_interlock_unordered = state.fs_pixel_interlock_unordered;
        shader.sample_interlock_ordered = state.fs_sample_interlock_ordered;
        shader.sample_interlock_unordered = state.fs_sample_interlock_unordered;
        shader.blend_support = state.fs_blend_support;
        shader.bindless_sampler = state.bindless_sampler_specified;
        shader.bindless_image = state.bindless_image_specified;
        shader.bound_sampler = state.bound_sampler_specified;
        shader.bound_image = state.bound_image_specified;
        shader.redeclares_gl_layer = state.redeclares_gl_layer;
        shader.layer_viewport_relative = state.layer_viewport_relative;
        shader
    }

    /// A number of a layout that has a limit. `message` tells what the limit is about.
    fn limited_constant(
        &mut self,
        name: &str,
        layout: Option<Rc<LayoutExpr>>,
        can_be_zero: bool,
        limit: u32,
        message: (&str, &str),
    ) -> Option<i32> {
        let layout = layout?;
        let value = self.layout_constant(name, Some(&layout), can_be_zero)? as i32;
        if value as u32 > limit {
            let (what, limit) = message;
            self.error(layout.loc, format_args!("{what} ({value}) exceeds {limit}"));
        }
        Some(value)
    }

    fn stage_info(&mut self) -> StageInfo {
        let input = self.state.in_qualifier.clone();
        let output = self.state.out_qualifier.clone();
        match self.state.stage {
            Stage::Vertex | Stage::Fragment => StageInfo::None,
            Stage::TessCtrl => {
                let is_specified = self.state.tcs_output_vertices_specified;
                let vertices = self.limited_constant(
                    "vertices",
                    output.vertices.filter(|_| is_specified),
                    false,
                    context::MAX_PATCH_VERTICES,
                    ("vertices", "GL_MAX_PATCH_VERTICES"),
                );
                StageInfo::TessCtrl {
                    vertices_out: vertices.unwrap_or(0),
                }
            }
            Stage::TessEval => StageInfo::TessEval {
                primitive_mode: if input.has(Flags::PRIM_TYPE) {
                    input.prim_type as i32
                } else {
                    UNKNOWN_PRIMITIVE
                },
                spacing: if input.has(Flags::VERTEX_SPACING) {
                    input.vertex_spacing as i32
                } else {
                    TessSpacing::Unspecified as i32
                },
                vertex_order: if input.has(Flags::ORDERING) {
                    input.ordering as i32
                } else {
                    0
                },
                point_mode: if input.has(Flags::POINT_MODE) {
                    input.point_mode.into()
                } else {
                    -1
                },
            },
            Stage::Geometry => {
                let vertices = self.limited_constant(
                    "max_vertices",
                    output
                        .max_vertices
                        .filter(|_| output.flags.has(Flags::MAX_VERTICES)),
                    true,
                    context::MAX_GEOMETRY_OUTPUT_VERTICES,
                    ("maximum output vertices", "GL_MAX_GEOMETRY_OUTPUT_VERTICES"),
                );
                let invocations = self.limited_constant(
                    "invocations",
                    input
                        .invocations
                        .filter(|_| input.flags.has(Flags::INVOCATIONS)),
                    false,
                    context::MAX_GEOMETRY_SHADER_INVOCATIONS,
                    ("invocations", "GL_MAX_GEOMETRY_SHADER_INVOCATIONS"),
                );
                StageInfo::Geometry {
                    vertices_out: vertices.unwrap_or(-1),
                    invocations: invocations.unwrap_or(0),
                    input_type: if self.state.gs_input_prim_type_specified {
                        input.prim_type as i32
                    } else {
                        UNKNOWN_PRIMITIVE
                    },
                    output_type: if output.flags.has(Flags::PRIM_TYPE) {
                        output.prim_type as i32
                    } else {
                        UNKNOWN_PRIMITIVE
                    },
                }
            }
            Stage::Compute => StageInfo::Compute {
                local_size: if self.state.cs_input_local_size_specified {
                    self.state.cs_input_local_size
                } else {
                    [0; 3]
                },
                local_size_variable: self.state.cs_input_local_size_variable_specified,
            },
        }
    }
}
