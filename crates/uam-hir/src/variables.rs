// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! The built-in variables and constants.

use uam_ast::Extension::*;
use uam_ir::{Constant, Declared, StateSlot, VarId, VarMode};
use uam_types::context::{self, stage};
use uam_types::slots::{frag_result, system_value, varying_slot, vert_attrib};
use uam_types::{InterpMode, Packing, Stage, StructField, Type};

use crate::Hir;

/// Numbers for pieces of the state of OpenGL.
#[doc(alias = "gl_state_index")]
mod token {
    pub const MATERIAL: i16 = 100;
    pub const LIGHT: i16 = 101;
    pub const LIGHTMODEL_AMBIENT: i16 = 102;
    pub const LIGHTMODEL_SCENECOLOR: i16 = 103;
    pub const LIGHTPROD: i16 = 104;
    pub const TEXGEN: i16 = 105;
    pub const FOG_COLOR: i16 = 106;
    pub const FOG_PARAMS: i16 = 107;
    pub const CLIPPLANE: i16 = 108;
    pub const POINT_SIZE: i16 = 109;
    pub const POINT_ATTENUATION: i16 = 110;
    pub const MODELVIEW_MATRIX: i16 = 111;
    pub const PROJECTION_MATRIX: i16 = 112;
    pub const MVP_MATRIX: i16 = 113;
    pub const TEXTURE_MATRIX: i16 = 114;
    pub const MATRIX_INVERSE: i16 = 116;
    pub const MATRIX_TRANSPOSE: i16 = 117;
    pub const MATRIX_INVTRANS: i16 = 118;
    pub const AMBIENT: i16 = 119;
    pub const DIFFUSE: i16 = 120;
    pub const SPECULAR: i16 = 121;
    pub const EMISSION: i16 = 122;
    pub const SHININESS: i16 = 123;
    pub const HALF_VECTOR: i16 = 124;
    pub const POSITION: i16 = 125;
    pub const ATTENUATION: i16 = 126;
    pub const SPOT_DIRECTION: i16 = 127;
    pub const SPOT_CUTOFF: i16 = 128;
    pub const TEXGEN_EYE_S: i16 = 129;
    pub const TEXGEN_OBJECT_S: i16 = 133;
    pub const TEXENV_COLOR: i16 = 137;
    pub const NUM_SAMPLES: i16 = 138;
    pub const DEPTH_RANGE: i16 = 139;
    pub const INTERNAL: i16 = 144;
    pub const CURRENT_ATTRIB: i16 = 145;
    pub const CURRENT_ATTRIB_MAYBE_VP_CLAMPED: i16 = 146;
    pub const NORMAL_SCALE: i16 = 147;
    pub const FOG_PARAMS_OPTIMIZED: i16 = 148;
}

const fn swizzle(x: i32, y: i32, z: i32, w: i32) -> i32 {
    x | y << 3 | z << 6 | w << 9
}

/// The four rows or columns of a matrix.
fn matrix_slots(name: &str) -> Option<Vec<StateSlot>> {
    let (matrix, kind) = name.split_once("Matrix")?;
    let modifier = match kind {
        "" => token::MATRIX_TRANSPOSE,
        "Inverse" => token::MATRIX_INVTRANS,
        "Transpose" => 0,
        _ => token::MATRIX_INVERSE,
    };
    let slot = |matrix, row, modifier, swizzle| StateSlot {
        tokens: [matrix, 0, row, row, modifier],
        swizzle,
    };
    let matrix = match matrix {
        "ModelView" => token::MODELVIEW_MATRIX,
        "Projection" => token::PROJECTION_MATRIX,
        "ModelViewProjection" => token::MVP_MATRIX,
        "Texture" => token::TEXTURE_MATRIX,
        _ => {
            let row = |row| {
                slot(
                    token::MODELVIEW_MATRIX,
                    row,
                    token::MATRIX_INVERSE,
                    swizzle(0, 1, 2, 2),
                )
            };
            return Some((0..3).map(row).collect());
        }
    };
    let row = |row| slot(matrix, row, modifier, swizzle(0, 1, 2, 3));
    Some((0..4).map(row).collect())
}

/// Where the value of a built-in uniform comes from, by the name without `gl_`.
#[doc(alias = "_mesa_glsl_get_builtin_uniform_desc")]
fn state_slots(name: &str) -> Vec<StateSlot> {
    use token::*;
    const ALL: i32 = swizzle(0, 1, 2, 3);
    /// One component for a scalar.
    const X: i32 = swizzle(0, 0, 0, 0);
    const Y: i32 = swizzle(1, 1, 1, 1);
    const Z: i32 = swizzle(2, 2, 2, 2);
    const W: i32 = swizzle(3, 3, 3, 3);

    if let Some(slots) = matrix_slots(name) {
        return slots;
    }
    let is_back = i16::from(name.starts_with("Back"));
    let plane = |first: i16| {
        let coordinate = name.bytes().last().and_then(|c| "STRQ".find(c as char));
        first + coordinate.unwrap_or(0) as i16
    };
    let light = |of| [LIGHT, 0, of, 0, 0];
    let material = |of| [MATERIAL, is_back, of, 0, 0];
    let product = |of| [LIGHTPROD, 0, is_back, of, 0];
    let one = |token| [token, 0, 0, 0, 0];
    let slots: &[_] = match name {
        "NumSamples" => &[(one(NUM_SAMPLES), X)],
        "DepthRange" => &[
            (one(DEPTH_RANGE), X),
            (one(DEPTH_RANGE), Y),
            (one(DEPTH_RANGE), Z),
        ],
        "ClipPlane" => &[(one(CLIPPLANE), ALL)],
        "Point" => &[
            (one(POINT_SIZE), X),
            (one(POINT_SIZE), Y),
            (one(POINT_SIZE), Z),
            (one(POINT_SIZE), W),
            (one(POINT_ATTENUATION), X),
            (one(POINT_ATTENUATION), Y),
            (one(POINT_ATTENUATION), Z),
        ],
        "FrontMaterial" | "BackMaterial" => &[
            (material(EMISSION), ALL),
            (material(AMBIENT), ALL),
            (material(DIFFUSE), ALL),
            (material(SPECULAR), ALL),
            (material(SHININESS), X),
        ],
        "LightSource" => &[
            (light(AMBIENT), ALL),
            (light(DIFFUSE), ALL),
            (light(SPECULAR), ALL),
            (light(POSITION), ALL),
            (light(HALF_VECTOR), ALL),
            (light(SPOT_DIRECTION), swizzle(0, 1, 2, 2)),
            (light(ATTENUATION), W),
            (light(SPOT_CUTOFF), X),
            (light(SPOT_DIRECTION), W),
            (light(ATTENUATION), X),
            (light(ATTENUATION), Y),
            (light(ATTENUATION), Z),
        ],
        "LightModel" => &[(one(LIGHTMODEL_AMBIENT), ALL)],
        "FrontLightModelProduct" | "BackLightModelProduct" => {
            &[([LIGHTMODEL_SCENECOLOR, is_back, 0, 0, 0], ALL)]
        }
        "FrontLightProduct" | "BackLightProduct" => &[
            (product(AMBIENT), ALL),
            (product(DIFFUSE), ALL),
            (product(SPECULAR), ALL),
        ],
        "TextureEnvColor" => &[(one(TEXENV_COLOR), ALL)],
        "Fog" => &[
            (one(FOG_COLOR), ALL),
            (one(FOG_PARAMS), X),
            (one(FOG_PARAMS), Y),
            (one(FOG_PARAMS), Z),
            (one(FOG_PARAMS), W),
        ],
        "NormalScale" => &[(one(NORMAL_SCALE), X)],
        "FogParamsOptimizedMESA" => &[([INTERNAL, FOG_PARAMS_OPTIMIZED, 0, 0, 0], ALL)],
        "CurrentAttribVertMESA" => &[([INTERNAL, CURRENT_ATTRIB, 0, 0, 0], ALL)],
        "CurrentAttribFragMESA" => &[([INTERNAL, CURRENT_ATTRIB_MAYBE_VP_CLAMPED, 0, 0, 0], ALL)],
        _ if name.starts_with("EyePlane") => &[([TEXGEN, 0, plane(TEXGEN_EYE_S), 0, 0], ALL)],
        _ => &[([TEXGEN, 0, plane(TEXGEN_OBJECT_S), 0, 0], ALL)],
    };
    slots
        .iter()
        .map(|&(tokens, swizzle)| StateSlot { tokens, swizzle })
        .collect()
}

fn array(element: Type, length: u32) -> Type {
    Type::array(element, length)
}

/// What a stage gives to the next one or gets from the one before it.
#[doc(alias = "per_vertex_accumulator")]
fn per_vertex_block(fields: &[StructField]) -> Type {
    Type::interface_instance(fields, Packing::Std140, false, "gl_PerVertex")
}

impl Hir<'_> {
    /// Declares everything that a shader of this version and stage knows from the start.
    #[doc(alias = "_mesa_glsl_initialize_variables")]
    pub(crate) fn add_builtin_variables(&mut self) {
        self.add_constants();
        self.add_uniforms();
        if self.state.has(ARB_shader_ballot) {
            use system_value::*;
            self.add_system_value(SUBGROUP_SIZE, Type::UINT, "gl_SubGroupSizeARB");
            self.add_system_value(SUBGROUP_INVOCATION, Type::UINT, "gl_SubGroupInvocationARB");
            for (slot, name) in [
                (SUBGROUP_EQ_MASK, "gl_SubGroupEqMaskARB"),
                (SUBGROUP_GE_MASK, "gl_SubGroupGeMaskARB"),
                (SUBGROUP_GT_MASK, "gl_SubGroupGtMaskARB"),
                (SUBGROUP_LE_MASK, "gl_SubGroupLeMaskARB"),
                (SUBGROUP_LT_MASK, "gl_SubGroupLtMaskARB"),
            ] {
                self.add_system_value(slot, Type::UINT64_T, name);
            }
        }
        self.add_varyings();
        match self.state.stage {
            Stage::Vertex => self.add_vertex_variables(),
            Stage::TessCtrl => self.add_tess_ctrl_variables(),
            Stage::TessEval => self.add_tess_eval_variables(),
            Stage::Geometry => self.add_geometry_variables(),
            Stage::Fragment => self.add_fragment_variables(),
            Stage::Compute => self.add_compute_variables(),
        }
    }

    fn is_compatibility(&self) -> bool {
        self.state.compat_shader || self.state.has(ARB_compatibility)
    }

    #[doc(alias = "add_variable")]
    fn add_builtin(&mut self, name: &'static str, ty: Type, mode: VarMode, slot: i32) -> VarId {
        let var = self.ir.new_var(ty, name, mode);
        let data = &mut self.ir[var].data;
        data.how_declared = Declared::Implicitly;
        data.read_only = mode != VarMode::ShaderOut;
        data.location = slot;
        data.explicit_location = slot >= 0;
        let body = self.ir.body;
        self.ir.declare(body, var);
        self.symbols.add_variable(name, var);
        var
    }

    fn add_input(&mut self, slot: i32, ty: Type, name: &'static str) -> VarId {
        self.add_builtin(name, ty, VarMode::ShaderIn, slot)
    }

    fn add_output(&mut self, slot: i32, ty: Type, name: &'static str) -> VarId {
        self.add_builtin(name, ty, VarMode::ShaderOut, slot)
    }

    fn add_system_value(&mut self, slot: i32, ty: Type, name: &'static str) -> VarId {
        self.add_builtin(name, ty, VarMode::SystemValue, slot)
    }

    fn flat(&mut self, var: VarId) {
        self.ir[var].data.interpolation = InterpMode::Flat;
    }

    fn patch(&mut self, var: VarId) {
        self.ir[var].data.patch = true;
    }

    fn add_uniform(&mut self, ty: Type, name: &'static str) {
        let var = self.add_builtin(name, ty, VarMode::Uniform, -1);
        let slots = state_slots(name.trim_start_matches("gl_"));
        let index = if name.starts_with("gl_CurrentAttrib") {
            2
        } else {
            1
        };
        self.ir[var].state_slots = if ty.is_array() {
            (0..ty.length as i16)
                .flat_map(|element| {
                    slots.iter().map(move |slot| {
                        let mut slot = *slot;
                        slot.tokens[index] = element;
                        slot
                    })
                })
                .collect()
        } else {
            slots
        };
    }

    fn add_constant(&mut self, name: &'static str, value: Constant) {
        let var = self.add_builtin(name, value.ty, VarMode::Auto, -1);
        let var = &mut self.ir[var];
        var.constant_value = Some(value.clone());
        var.constant_initializer = Some(value);
        var.data.has_initializer = true;
    }

    fn add_const(&mut self, name: &'static str, value: u32) {
        self.add_constant(name, (value as i32).into());
    }

    fn add_const_ivec3(&mut self, name: &'static str, values: [u32; 3]) {
        let mut constant = Constant::zero(Type::IVEC3);
        for (i, value) in values.into_iter().enumerate() {
            constant.set_i32(i, value as i32);
        }
        self.add_constant(name, constant);
    }

    fn add_constants(&mut self) {
        let max_attribs = stage::MAX_ATTRIBS[Stage::Vertex as usize];
        let inputs = |of: Stage| stage::MAX_INPUT_COMPONENTS[of as usize];
        let has_geometry = self.state.has_geometry_shader();
        let has_tess = self.state.has_tessellation_shader();
        let es = self.state.es_shader;

        self.add_const("gl_MaxVertexAttribs", max_attribs);
        self.add_const(
            "gl_MaxVertexTextureImageUnits",
            stage::MAX_TEXTURE_IMAGE_UNITS,
        );
        self.add_const(
            "gl_MaxCombinedTextureImageUnits",
            context::MAX_COMBINED_TEXTURE_IMAGE_UNITS,
        );
        self.add_const("gl_MaxTextureImageUnits", stage::MAX_TEXTURE_IMAGE_UNITS);
        self.add_const("gl_MaxDrawBuffers", context::MAX_DRAW_BUFFERS);
        if !es {
            for name in [
                "gl_MaxFragmentUniformComponents",
                "gl_MaxVertexUniformComponents",
            ] {
                self.add_const(name, stage::MAX_UNIFORM_COMPONENTS);
            }
        }
        if self.state.is_version(410, 100) {
            for name in ["gl_MaxVertexUniformVectors", "gl_MaxFragmentUniformVectors"] {
                self.add_const(name, stage::MAX_UNIFORM_COMPONENTS / 4);
            }
            if self.state.is_version(0, 300) {
                self.add_const(
                    "gl_MaxVertexOutputVectors",
                    stage::MAX_OUTPUT_COMPONENTS / 4,
                );
                self.add_const("gl_MaxFragmentInputVectors", inputs(Stage::Fragment) / 4);
            } else {
                self.add_const("gl_MaxVaryingVectors", context::MAX_VARYING);
            }
        } else {
            self.add_const("gl_MaxVaryingFloats", context::MAX_VARYING * 4);
        }
        if self.state.is_version(130, 0) && self.state.has(ARB_shading_language_420pack)
            || self.state.is_version(420, 300)
        {
            let (min, max) = (
                context::MIN_PROGRAM_TEXEL_OFFSET,
                context::MAX_PROGRAM_TEXEL_OFFSET,
            );
            self.add_constant("gl_MinProgramTexelOffset", min.into());
            self.add_constant("gl_MaxProgramTexelOffset", max.into());
        }
        if self.state.has_clip_distance() {
            self.add_const("gl_MaxClipDistances", context::MAX_CLIP_PLANES);
        }
        if self.state.is_version(130, 0) {
            self.add_const("gl_MaxVaryingComponents", context::MAX_VARYING * 4);
        }
        if self.state.has_cull_distance() {
            self.add_const("gl_MaxCullDistances", context::MAX_CLIP_PLANES);
            self.add_const(
                "gl_MaxCombinedClipAndCullDistances",
                context::MAX_CLIP_PLANES,
            );
        }
        if has_geometry {
            for (name, value) in [
                ("gl_MaxVertexOutputComponents", stage::MAX_OUTPUT_COMPONENTS),
                ("gl_MaxGeometryInputComponents", inputs(Stage::Geometry)),
                (
                    "gl_MaxGeometryOutputComponents",
                    stage::MAX_OUTPUT_COMPONENTS,
                ),
                ("gl_MaxFragmentInputComponents", inputs(Stage::Fragment)),
                (
                    "gl_MaxGeometryTextureImageUnits",
                    stage::MAX_TEXTURE_IMAGE_UNITS,
                ),
                (
                    "gl_MaxGeometryOutputVertices",
                    context::MAX_GEOMETRY_OUTPUT_VERTICES,
                ),
                (
                    "gl_MaxGeometryTotalOutputComponents",
                    context::MAX_GEOMETRY_TOTAL_OUTPUT_COMPONENTS,
                ),
                (
                    "gl_MaxGeometryUniformComponents",
                    stage::MAX_UNIFORM_COMPONENTS,
                ),
                (
                    "gl_MaxGeometryVaryingComponents",
                    stage::MAX_OUTPUT_COMPONENTS,
                ),
            ] {
                self.add_const(name, value);
            }
        }
        if self.is_compatibility() {
            self.add_const("gl_MaxLights", context::MAX_LIGHTS);
            self.add_const("gl_MaxClipPlanes", context::MAX_CLIP_PLANES);
            self.add_const("gl_MaxTextureUnits", context::MAX_TEXTURE_UNITS);
            self.add_const("gl_MaxTextureCoords", context::MAX_TEXTURE_COORD_UNITS);
        }
        if self.state.has_atomic_counters() {
            self.add_const("gl_MaxVertexAtomicCounters", stage::MAX_ATOMIC_COUNTERS);
            self.add_const("gl_MaxFragmentAtomicCounters", stage::MAX_ATOMIC_COUNTERS);
            self.add_const(
                "gl_MaxCombinedAtomicCounters",
                context::MAX_COMBINED_ATOMIC_COUNTERS,
            );
            self.add_const(
                "gl_MaxAtomicCounterBindings",
                context::MAX_ATOMIC_BUFFER_BINDINGS,
            );
            if has_geometry {
                self.add_const("gl_MaxGeometryAtomicCounters", stage::MAX_ATOMIC_COUNTERS);
            }
            if self.state.is_version(110, 320) {
                self.add_const(
                    "gl_MaxTessControlAtomicCounters",
                    stage::MAX_ATOMIC_COUNTERS,
                );
                self.add_const(
                    "gl_MaxTessEvaluationAtomicCounters",
                    stage::MAX_ATOMIC_COUNTERS,
                );
            }
        }
        if self.state.is_version(420, 310) {
            self.add_const(
                "gl_MaxVertexAtomicCounterBuffers",
                stage::MAX_ATOMIC_BUFFERS,
            );
            self.add_const(
                "gl_MaxFragmentAtomicCounterBuffers",
                stage::MAX_ATOMIC_BUFFERS,
            );
            self.add_const(
                "gl_MaxCombinedAtomicCounterBuffers",
                context::MAX_COMBINED_ATOMIC_BUFFERS,
            );
            self.add_const(
                "gl_MaxAtomicCounterBufferSize",
                context::MAX_ATOMIC_BUFFER_SIZE,
            );
            if has_geometry {
                self.add_const(
                    "gl_MaxGeometryAtomicCounterBuffers",
                    stage::MAX_ATOMIC_BUFFERS,
                );
            }
            if self.state.is_version(110, 320) {
                for name in [
                    "gl_MaxTessControlAtomicCounterBuffers",
                    "gl_MaxTessEvaluationAtomicCounterBuffers",
                ] {
                    self.add_const(name, stage::MAX_ATOMIC_BUFFERS);
                }
            }
        }
        if self.state.is_version(430, 310) || self.state.has(ARB_compute_shader) {
            for (name, value) in [
                (
                    "gl_MaxComputeAtomicCounterBuffers",
                    stage::MAX_ATOMIC_BUFFERS,
                ),
                ("gl_MaxComputeAtomicCounters", stage::MAX_ATOMIC_COUNTERS),
                ("gl_MaxComputeImageUniforms", stage::MAX_IMAGE_UNIFORMS),
                (
                    "gl_MaxComputeTextureImageUnits",
                    stage::MAX_TEXTURE_IMAGE_UNITS,
                ),
                (
                    "gl_MaxComputeUniformComponents",
                    stage::MAX_UNIFORM_COMPONENTS,
                ),
            ] {
                self.add_const(name, value);
            }
            self.add_const_ivec3(
                "gl_MaxComputeWorkGroupCount",
                context::MAX_COMPUTE_WORK_GROUP_COUNT,
            );
            self.add_const_ivec3(
                "gl_MaxComputeWorkGroupSize",
                context::MAX_COMPUTE_WORK_GROUP_SIZE,
            );
        }
        if self.state.has_enhanced_layouts() {
            self.add_const(
                "gl_MaxTransformFeedbackBuffers",
                context::MAX_TRANSFORM_FEEDBACK_BUFFERS,
            );
            self.add_const(
                "gl_MaxTransformFeedbackInterleavedComponents",
                context::MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS,
            );
        }
        if self.state.has_shader_image_load_store() {
            self.add_const("gl_MaxImageUnits", context::MAX_IMAGE_UNITS);
            self.add_const("gl_MaxVertexImageUniforms", stage::MAX_IMAGE_UNIFORMS);
            self.add_const("gl_MaxFragmentImageUniforms", stage::MAX_IMAGE_UNIFORMS);
            self.add_const(
                "gl_MaxCombinedImageUniforms",
                context::MAX_COMBINED_IMAGE_UNIFORMS,
            );
            if has_geometry {
                self.add_const("gl_MaxGeometryImageUniforms", stage::MAX_IMAGE_UNIFORMS);
            }
            if !es {
                self.add_const(
                    "gl_MaxCombinedImageUnitsAndFragmentOutputs",
                    context::MAX_COMBINED_SHADER_OUTPUT_RESOURCES,
                );
                self.add_const("gl_MaxImageSamples", context::MAX_IMAGE_SAMPLES);
            }
            if has_tess {
                self.add_const("gl_MaxTessControlImageUniforms", stage::MAX_IMAGE_UNIFORMS);
                self.add_const(
                    "gl_MaxTessEvaluationImageUniforms",
                    stage::MAX_IMAGE_UNIFORMS,
                );
            }
        }
        if self.state.is_version(440, 310) || self.state.has(ARB_ES3_1_compatibility) {
            self.add_const(
                "gl_MaxCombinedShaderOutputResources",
                context::MAX_COMBINED_SHADER_OUTPUT_RESOURCES,
            );
        }
        if self.state.is_version(410, 0)
            || self.state.has(ARB_viewport_array)
            || self.state.has(OES_viewport_array)
        {
            self.add_const("gl_MaxViewports", context::MAX_VIEWPORTS);
        }
        if has_tess {
            for (name, value) in [
                ("gl_MaxPatchVertices", context::MAX_PATCH_VERTICES),
                ("gl_MaxTessGenLevel", context::MAX_TESS_GEN_LEVEL),
                ("gl_MaxTessControlInputComponents", inputs(Stage::TessCtrl)),
                (
                    "gl_MaxTessControlOutputComponents",
                    stage::MAX_OUTPUT_COMPONENTS,
                ),
                (
                    "gl_MaxTessControlTextureImageUnits",
                    stage::MAX_TEXTURE_IMAGE_UNITS,
                ),
                (
                    "gl_MaxTessEvaluationInputComponents",
                    inputs(Stage::TessEval),
                ),
                (
                    "gl_MaxTessEvaluationOutputComponents",
                    stage::MAX_OUTPUT_COMPONENTS,
                ),
                (
                    "gl_MaxTessEvaluationTextureImageUnits",
                    stage::MAX_TEXTURE_IMAGE_UNITS,
                ),
                (
                    "gl_MaxTessPatchComponents",
                    context::MAX_TESS_PATCH_COMPONENTS,
                ),
                (
                    "gl_MaxTessControlTotalOutputComponents",
                    context::MAX_TESS_CONTROL_TOTAL_OUTPUT_COMPONENTS,
                ),
                (
                    "gl_MaxTessControlUniformComponents",
                    stage::MAX_UNIFORM_COMPONENTS,
                ),
                (
                    "gl_MaxTessEvaluationUniformComponents",
                    stage::MAX_UNIFORM_COMPONENTS,
                ),
            ] {
                self.add_const(name, value);
            }
        }
        if self.state.is_version(450, 320)
            || self.state.has(OES_sample_variables)
            || self.state.has(ARB_ES3_1_compatibility)
        {
            self.add_const("gl_MaxSamples", context::MAX_SAMPLES);
        }
    }

    fn add_uniforms(&mut self) {
        if self.state.is_version(400, 320)
            || self.state.has(ARB_sample_shading)
            || self.state.has(OES_sample_variables)
        {
            self.add_uniform(Type::INT, "gl_NumSamples");
        }
        self.add_uniform(Type::GL_DEPTHRANGEPARAMETERS, "gl_DepthRange");
        let vec4s = |length: i32| array(Type::VEC4, length as u32);
        self.add_uniform(vec4s(vert_attrib::MAX), "gl_CurrentAttribVertMESA");
        self.add_uniform(vec4s(varying_slot::MAX), "gl_CurrentAttribFragMESA");
        if !self.is_compatibility() {
            return;
        }
        for name in [
            "gl_ModelViewMatrix",
            "gl_ProjectionMatrix",
            "gl_ModelViewProjectionMatrix",
        ] {
            self.add_uniform(Type::MAT4, name);
        }
        self.add_uniform(Type::MAT3, "gl_NormalMatrix");
        for name in [
            "gl_ModelViewMatrixInverse",
            "gl_ProjectionMatrixInverse",
            "gl_ModelViewProjectionMatrixInverse",
            "gl_ModelViewMatrixTranspose",
            "gl_ProjectionMatrixTranspose",
            "gl_ModelViewProjectionMatrixTranspose",
            "gl_ModelViewMatrixInverseTranspose",
            "gl_ProjectionMatrixInverseTranspose",
            "gl_ModelViewProjectionMatrixInverseTranspose",
        ] {
            self.add_uniform(Type::MAT4, name);
        }
        self.add_uniform(Type::FLOAT, "gl_NormalScale");
        self.add_uniform(Type::GL_LIGHTMODELPARAMETERS, "gl_LightModel");
        self.add_uniform(Type::VEC4, "gl_FogParamsOptimizedMESA");
        // The driver has no units, lights and coordinates of this kind, so the arrays have no size.
        let coords = context::MAX_TEXTURE_COORD_UNITS;
        for name in [
            "gl_TextureMatrix",
            "gl_TextureMatrixInverse",
            "gl_TextureMatrixTranspose",
            "gl_TextureMatrixInverseTranspose",
        ] {
            self.add_uniform(array(Type::MAT4, coords), name);
        }
        self.add_uniform(array(Type::VEC4, context::MAX_CLIP_PLANES), "gl_ClipPlane");
        self.add_uniform(Type::GL_POINTPARAMETERS, "gl_Point");
        self.add_uniform(Type::GL_MATERIALPARAMETERS, "gl_FrontMaterial");
        self.add_uniform(Type::GL_MATERIALPARAMETERS, "gl_BackMaterial");
        self.add_uniform(
            array(Type::GL_LIGHTSOURCEPARAMETERS, context::MAX_LIGHTS),
            "gl_LightSource",
        );
        self.add_uniform(Type::GL_LIGHTMODELPRODUCTS, "gl_FrontLightModelProduct");
        self.add_uniform(Type::GL_LIGHTMODELPRODUCTS, "gl_BackLightModelProduct");
        let products = array(Type::GL_LIGHTPRODUCTS, context::MAX_LIGHTS);
        self.add_uniform(products, "gl_FrontLightProduct");
        self.add_uniform(products, "gl_BackLightProduct");
        self.add_uniform(
            array(Type::VEC4, context::MAX_TEXTURE_UNITS),
            "gl_TextureEnvColor",
        );
        for name in [
            "gl_EyePlaneS",
            "gl_EyePlaneT",
            "gl_EyePlaneR",
            "gl_EyePlaneQ",
            "gl_ObjectPlaneS",
            "gl_ObjectPlaneT",
            "gl_ObjectPlaneR",
            "gl_ObjectPlaneQ",
        ] {
            self.add_uniform(array(Type::VEC4, coords), name);
        }
        self.add_uniform(Type::GL_FOGPARAMETERS, "gl_Fog");
    }

    fn add_varyings(&mut self) {
        use varying_slot::*;
        let stage = self.state.stage;
        let compatibility = self.is_compatibility();
        let mut varyings = Vec::new();
        if stage != Stage::Fragment {
            varyings.push((POS, Type::VEC4, "gl_Position"));
            let has_point_size = match stage {
                _ if !self.state.es_shader => true,
                Stage::Vertex => true,
                Stage::Geometry => {
                    self.state.has(OES_geometry_point_size)
                        || self.state.has(EXT_geometry_point_size)
                }
                Stage::TessCtrl | Stage::TessEval => {
                    self.state.has(OES_tessellation_point_size)
                        || self.state.has(EXT_tessellation_point_size)
                }
                _ => false,
            };
            if has_point_size {
                varyings.push((PSIZ, Type::FLOAT, "gl_PointSize"));
            }
        }
        let distances = array(Type::FLOAT, 0);
        if self.state.has_clip_distance() {
            varyings.push((CLIP_DIST0, distances, "gl_ClipDistance"));
        }
        if self.state.has_cull_distance() {
            varyings.push((CULL_DIST0, distances, "gl_CullDistance"));
        }
        if compatibility {
            varyings.push((TEX0, array(Type::VEC4, 0), "gl_TexCoord"));
            varyings.push((FOGC, Type::FLOAT, "gl_FogFragCoord"));
            let colors: &[_] = if stage == Stage::Fragment {
                &[(COL0, "gl_Color"), (COL1, "gl_SecondaryColor")]
            } else {
                &[
                    (CLIP_VERTEX, "gl_ClipVertex"),
                    (COL0, "gl_FrontColor"),
                    (BFC0, "gl_BackColor"),
                    (COL1, "gl_FrontSecondaryColor"),
                    (BFC1, "gl_BackSecondaryColor"),
                ]
            };
            varyings.extend(colors.iter().map(|&(slot, name)| (slot, Type::VEC4, name)));
        }

        match stage {
            Stage::Compute => return,
            Stage::Fragment => {
                for (slot, ty, name) in varyings {
                    self.add_input(slot, ty, name);
                }
                return;
            }
            _ => {}
        }
        let fields: Vec<_> = varyings
            .into_iter()
            .map(|(location, ty, name)| StructField {
                location,
                offset: -1,
                xfb_buffer: -1,
                xfb_stride: -1,
                ..StructField::new(ty, name)
            })
            .collect();
        let block = per_vertex_block(&fields);
        let vertices = match stage {
            Stage::Vertex => None,
            Stage::Geometry => Some(0),
            _ => Some(context::MAX_PATCH_VERTICES),
        };
        if let Some(vertices) = vertices {
            self.add_input(-1, array(block, vertices), "gl_in");
        }
        if stage == Stage::TessCtrl {
            self.add_output(-1, array(block, 0), "gl_out");
            return;
        }
        for field in fields {
            let var = self.add_output(field.location, field.ty, field.name);
            self.ir[var].init_interface_type(block);
        }
    }

    fn add_vertex_variables(&mut self) {
        use system_value::*;
        if self.state.is_version(130, 300) {
            self.add_system_value(VERTEX_ID, Type::INT, "gl_VertexID");
        }
        if self.state.is_version(460, 0) {
            self.add_system_value(BASE_VERTEX, Type::INT, "gl_BaseVertex");
            self.add_system_value(BASE_INSTANCE, Type::INT, "gl_BaseInstance");
            self.add_system_value(DRAW_ID, Type::INT, "gl_DrawID");
        }
        if self.state.has(ARB_draw_instanced) {
            self.add_system_value(INSTANCE_ID, Type::INT, "gl_InstanceIDARB");
        }
        if self.state.has(ARB_draw_instanced) || self.state.is_version(140, 300) {
            self.add_system_value(INSTANCE_ID, Type::INT, "gl_InstanceID");
        }
        if self.state.has(ARB_shader_draw_parameters) {
            self.add_system_value(BASE_VERTEX, Type::INT, "gl_BaseVertexARB");
            self.add_system_value(BASE_INSTANCE, Type::INT, "gl_BaseInstanceARB");
            self.add_system_value(DRAW_ID, Type::INT, "gl_DrawIDARB");
        }
        let any =
            self.state.has(ARB_shader_viewport_layer_array) || self.state.has(NV_viewport_array2);
        if any || self.state.has(AMD_vertex_shader_layer) {
            let var = self.add_output(varying_slot::LAYER, Type::INT, "gl_Layer");
            self.flat(var);
        }
        if any || self.state.has(AMD_vertex_shader_viewport_index) {
            let var = self.add_output(varying_slot::VIEWPORT, Type::INT, "gl_ViewportIndex");
            self.flat(var);
        }
        self.add_viewport_mask();
        if self.is_compatibility() {
            use vert_attrib::*;
            for (slot, ty, name) in [
                (POS, Type::VEC4, "gl_Vertex"),
                (NORMAL, Type::VEC3, "gl_Normal"),
                (COLOR0, Type::VEC4, "gl_Color"),
                (COLOR1, Type::VEC4, "gl_SecondaryColor"),
                (TEX0, Type::VEC4, "gl_MultiTexCoord0"),
                (TEX1, Type::VEC4, "gl_MultiTexCoord1"),
                (TEX2, Type::VEC4, "gl_MultiTexCoord2"),
                (TEX3, Type::VEC4, "gl_MultiTexCoord3"),
                (TEX4, Type::VEC4, "gl_MultiTexCoord4"),
                (TEX5, Type::VEC4, "gl_MultiTexCoord5"),
                (TEX6, Type::VEC4, "gl_MultiTexCoord6"),
                (TEX7, Type::VEC4, "gl_MultiTexCoord7"),
                (FOG, Type::FLOAT, "gl_FogCoord"),
            ] {
                self.add_input(slot, ty, name);
            }
        }
    }

    fn add_viewport_mask(&mut self) {
        if self.state.has(NV_viewport_array2) {
            let ty = array(Type::INT, 1);
            self.add_output(varying_slot::VIEWPORT_MASK, ty, "gl_ViewportMask");
        }
    }

    fn add_tess_ctrl_variables(&mut self) {
        self.add_system_value(system_value::PRIMITIVE_ID, Type::INT, "gl_PrimitiveID");
        self.add_system_value(system_value::INVOCATION_ID, Type::INT, "gl_InvocationID");
        self.add_system_value(system_value::VERTICES_IN, Type::INT, "gl_PatchVerticesIn");
        let (outer, inner) = (array(Type::FLOAT, 4), array(Type::FLOAT, 2));
        let var = self.add_output(varying_slot::TESS_LEVEL_OUTER, outer, "gl_TessLevelOuter");
        self.patch(var);
        let var = self.add_output(varying_slot::TESS_LEVEL_INNER, inner, "gl_TessLevelInner");
        self.patch(var);
        // The driver has no place for the box.
        for (name, on) in [
            (
                "gl_BoundingBoxEXT",
                self.state.has(EXT_primitive_bounding_box),
            ),
            (
                "gl_BoundingBoxOES",
                self.state.has(OES_primitive_bounding_box),
            ),
            (
                "gl_BoundingBox",
                self.state.is_version(0, 320) || self.state.has(ARB_ES3_2_compatibility),
            ),
        ] {
            if on {
                let var = self.add_output(-1, array(Type::VEC4, 2), name);
                self.patch(var);
            }
        }
        if self.state.has(NV_viewport_array2) {
            self.add_output(-1, Type::INT, "gl_Layer");
            self.add_output(-1, Type::INT, "gl_ViewportIndex");
            self.add_output(-1, array(Type::INT, 1), "gl_ViewportMask");
        }
    }

    fn add_tess_eval_variables(&mut self) {
        use system_value::*;
        self.add_system_value(PRIMITIVE_ID, Type::INT, "gl_PrimitiveID");
        self.add_system_value(VERTICES_IN, Type::INT, "gl_PatchVerticesIn");
        self.add_system_value(TESS_COORD, Type::VEC3, "gl_TessCoord");
        self.add_system_value(TESS_LEVEL_OUTER, array(Type::FLOAT, 4), "gl_TessLevelOuter");
        self.add_system_value(TESS_LEVEL_INNER, array(Type::FLOAT, 2), "gl_TessLevelInner");
        if self.state.has(ARB_shader_viewport_layer_array) || self.state.has(NV_viewport_array2) {
            let var = self.add_output(varying_slot::LAYER, Type::INT, "gl_Layer");
            self.flat(var);
            let var = self.add_output(varying_slot::VIEWPORT, Type::INT, "gl_ViewportIndex");
            self.flat(var);
        }
        self.add_viewport_mask();
    }

    fn add_geometry_variables(&mut self) {
        let var = self.add_output(varying_slot::LAYER, Type::INT, "gl_Layer");
        self.flat(var);
        if self.state.is_version(410, 0)
            || self.state.has(ARB_viewport_array)
            || self.state.has(OES_viewport_array)
        {
            let var = self.add_output(varying_slot::VIEWPORT, Type::INT, "gl_ViewportIndex");
            self.flat(var);
        }
        self.add_viewport_mask();
        if self.state.is_version(400, 320)
            || self.state.has(ARB_gpu_shader5)
            || self.state.has(OES_geometry_shader)
            || self.state.has(EXT_geometry_shader)
        {
            self.add_system_value(system_value::INVOCATION_ID, Type::INT, "gl_InvocationID");
        }
        let var = self.add_input(varying_slot::PRIMITIVE_ID, Type::INT, "gl_PrimitiveIDIn");
        self.flat(var);
        let var = self.add_output(varying_slot::PRIMITIVE_ID, Type::INT, "gl_PrimitiveID");
        self.flat(var);
    }

    fn add_fragment_variables(&mut self) {
        self.add_input(varying_slot::POS, Type::VEC4, "gl_FragCoord");
        self.add_system_value(system_value::FRONT_FACE, Type::BOOL, "gl_FrontFacing");
        if self.state.is_version(120, 100) {
            self.add_input(varying_slot::PNTC, Type::VEC2, "gl_PointCoord");
        }
        if self.state.has_geometry_shader() {
            let var = self.add_input(varying_slot::PRIMITIVE_ID, Type::INT, "gl_PrimitiveID");
            self.flat(var);
        }
        if self.is_compatibility() || !self.state.is_version(420, 300) {
            let data = array(Type::VEC4, context::MAX_DRAW_BUFFERS);
            self.add_output(frag_result::COLOR, Type::VEC4, "gl_FragColor");
            self.add_output(frag_result::DATA0, data, "gl_FragData");
        }
        if self.state.is_version(110, 300) {
            self.add_output(frag_result::DEPTH, Type::FLOAT, "gl_FragDepth");
        }
        if self.state.has(EXT_frag_depth) {
            self.add_output(frag_result::DEPTH, Type::FLOAT, "gl_FragDepthEXT");
        }
        for (extension, name) in [
            (ARB_shader_stencil_export, "gl_FragStencilRefARB"),
            (AMD_shader_stencil_export, "gl_FragStencilRefAMD"),
        ] {
            if self.state.has(extension) {
                let var = self.add_output(frag_result::STENCIL, Type::INT, name);
                if self.state.extensions.warns(extension) {
                    let extension = format!("GL_{}", extension.name());
                    self.ir[var].data.enable_extension_warning(&extension);
                }
            }
        }
        if self.state.is_version(400, 320)
            || self.state.has(ARB_sample_shading)
            || self.state.has(OES_sample_variables)
        {
            self.add_system_value(system_value::SAMPLE_ID, Type::INT, "gl_SampleID");
            self.add_system_value(system_value::SAMPLE_POS, Type::VEC2, "gl_SamplePosition");
            self.add_output(
                frag_result::SAMPLE_MASK,
                array(Type::INT, 1),
                "gl_SampleMask",
            );
        }
        if self.state.is_version(400, 320)
            || self.state.has(ARB_gpu_shader5)
            || self.state.has(OES_sample_variables)
        {
            let mask = array(Type::INT, 1);
            self.add_system_value(system_value::SAMPLE_MASK_IN, mask, "gl_SampleMaskIn");
        }
        if self.state.is_version(430, 320)
            || self.state.has(ARB_fragment_layer_viewport)
            || self.state.has(OES_geometry_shader)
            || self.state.has(EXT_geometry_shader)
            || self.state.has(NV_viewport_array2)
        {
            let var = self.add_input(varying_slot::LAYER, Type::INT, "gl_Layer");
            self.flat(var);
        }
        if self.state.is_version(430, 0)
            || self.state.has(ARB_fragment_layer_viewport)
            || self.state.has(OES_viewport_array)
            || self.state.has(NV_viewport_array2)
        {
            let var = self.add_input(varying_slot::VIEWPORT, Type::INT, "gl_ViewportIndex");
            self.flat(var);
        }
        if self.state.is_version(450, 310) || self.state.has(ARB_ES3_1_compatibility) {
            self.add_system_value(
                system_value::HELPER_INVOCATION,
                Type::BOOL,
                "gl_HelperInvocation",
            );
        }
    }

    fn add_compute_variables(&mut self) {
        use system_value::*;
        self.add_system_value(LOCAL_INVOCATION_ID, Type::UVEC3, "gl_LocalInvocationID");
        self.add_system_value(WORK_GROUP_ID, Type::UVEC3, "gl_WorkGroupID");
        self.add_system_value(NUM_WORK_GROUPS, Type::UVEC3, "gl_NumWorkGroups");
        if self.state.has(ARB_compute_variable_group_size) {
            self.add_system_value(LOCAL_GROUP_SIZE, Type::UVEC3, "gl_LocalGroupSizeARB");
        }
        self.add_system_value(GLOBAL_INVOCATION_ID, Type::UVEC3, "gl_GlobalInvocationID");
        self.add_system_value(
            LOCAL_INVOCATION_INDEX,
            Type::UINT,
            "gl_LocalInvocationIndex",
        );
    }
}
