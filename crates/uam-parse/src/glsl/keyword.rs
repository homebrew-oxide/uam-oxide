// SPDX-License-Identifier: MIT
// Copyright (c) 2008, 2009 Intel Corporation

//! The words of the language.

use uam_ast::{Extension::*, State};
use uam_types::Type;

use super::token;

#[derive(Clone, Copy, Debug)]
pub enum Meaning {
    Token(u16),
    Type(Type),
    Bool(bool),
}

/// The first versions of desktop OpenGL and OpenGL ES that have something. 0 is for none.
type Versions = (u32, u32);

const ALWAYS: Versions = (110, 100);
const NEVER: Versions = (0, 0);

pub struct Keyword {
    name: &'static str,
    /// From these versions on the word cannot be a name.
    reserved: Versions,
    /// From these versions on the word is a part of the language.
    allowed: Versions,
    /// Whether an extension adds the word to a lower version.
    is_added: fn(&State) -> bool,
    meaning: Meaning,
}

/// What a word is in a shader.
pub enum Word {
    Keyword(Meaning),
    Reserved,
    Name,
}

#[doc(alias = "KEYWORD_WITH_ALT")]
#[doc(alias = "TYPE_WITH_ALT")]
pub fn find(state: &State, word: &str) -> Word {
    let Ok(index) = KEYWORDS.binary_search_by_key(&word, |keyword| keyword.name) else {
        return Word::Name;
    };
    let keyword = &KEYWORDS[index];
    let is_version = |versions: Versions| state.is_version(versions.0, versions.1);
    if is_version(keyword.allowed) || (keyword.is_added)(state) {
        Word::Keyword(keyword.meaning)
    } else if is_version(keyword.reserved) {
        Word::Reserved
    } else {
        Word::Name
    }
}

const fn keyword(
    name: &'static str,
    reserved: Versions,
    allowed: Versions,
    is_added: fn(&State) -> bool,
    meaning: Meaning,
) -> Keyword {
    Keyword {
        name,
        reserved,
        allowed,
        is_added,
        meaning,
    }
}

const fn token(number: u16) -> Meaning {
    Meaning::Token(number)
}

const fn ty(ty: Type) -> Meaning {
    Meaning::Type(ty)
}

fn never(_: &State) -> bool {
    false
}

/// The word is gone in OpenGL ES 3.00.
fn before_es3(state: &State) -> bool {
    !state.is_version(0, 300)
}

fn atomic_counters(state: &State) -> bool {
    state.has(ARB_shader_atomic_counters)
}

fn compute(state: &State) -> bool {
    state.has(ARB_compute_shader)
}

fn cube_arrays(state: &State) -> bool {
    state.has(ARB_texture_cube_map_array) || es_cube_arrays(state)
}

fn desktop_uniform_buffers(state: &State) -> bool {
    uniform_buffers(state) && !state.es_shader
}

fn doubles(state: &State) -> bool {
    state.has(ARB_gpu_shader_fp64)
}

fn es_cube_arrays(state: &State) -> bool {
    state.has(OES_texture_cube_map_array) || state.has(EXT_texture_cube_map_array)
}

fn external_images(state: &State) -> bool {
    state.has(OES_EGL_image_external) || state.has(OES_EGL_image_external_essl3)
}

fn gpu_shader5(state: &State) -> bool {
    state.has(ARB_gpu_shader5) || state.has(EXT_gpu_shader5) || state.has(OES_gpu_shader5)
}

fn image_buffers(state: &State) -> bool {
    images(state) || texture_buffers(state)
}

fn image_cube_arrays(state: &State) -> bool {
    images(state) || es_cube_arrays(state)
}

fn images(state: &State) -> bool {
    state.has(ARB_shader_image_load_store)
}

fn int64(state: &State) -> bool {
    state.has(ARB_gpu_shader_int64) || state.has(AMD_gpu_shader_int64)
}

fn layout(state: &State) -> bool {
    [
        ARB_bindless_texture,
        KHR_blend_equation_advanced,
        AMD_conservative_depth,
        ARB_conservative_depth,
        ARB_explicit_attrib_location,
        ARB_explicit_uniform_location,
        ARB_post_depth_coverage,
        ARB_uniform_buffer_object,
        ARB_fragment_coord_conventions,
        ARB_shading_language_420pack,
        ARB_compute_shader,
        ARB_tessellation_shader,
        EXT_shader_framebuffer_fetch_non_coherent,
    ]
    .into_iter()
    .any(|extension| state.has(extension))
        || state.has_separate_shader_objects()
}

fn memory(state: &State) -> bool {
    images(state) || storage_buffers(state)
}

fn multisample(state: &State) -> bool {
    state.has(ARB_texture_multisample)
}

fn multisample_arrays(state: &State) -> bool {
    multisample(state) || state.has(OES_texture_storage_multisample_2d_array)
}

fn rectangles(state: &State) -> bool {
    state.has(ARB_texture_rectangle)
}

fn samples(state: &State) -> bool {
    state.has(ARB_gpu_shader5) || state.has(OES_shader_multisample_interpolation)
}

fn storage_buffers(state: &State) -> bool {
    state.has(ARB_shader_storage_buffer_object)
}

fn subroutines(state: &State) -> bool {
    state.has(ARB_shader_subroutine)
}

fn tessellation(state: &State) -> bool {
    state.has_tessellation_shader()
}

fn texture_buffers(state: &State) -> bool {
    state.has(EXT_texture_buffer) || state.has(OES_texture_buffer)
}

fn uniform_buffers(state: &State) -> bool {
    state.has(ARB_uniform_buffer_object)
}

/// Sorted by name.
const KEYWORDS: &[Keyword] = &[
    keyword("active", (130, 300), NEVER, never, token(token::ACTIVE)),
    keyword("asm", (110, 100), NEVER, never, token(token::ASM)),
    keyword(
        "atomic_uint",
        (420, 300),
        (420, 310),
        atomic_counters,
        ty(Type::ATOMIC_UINT),
    ),
    keyword(
        "attribute",
        (0, 300),
        NEVER,
        before_es3,
        token(token::ATTRIBUTE),
    ),
    keyword("bool", ALWAYS, ALWAYS, never, ty(Type::BOOL)),
    keyword("break", ALWAYS, ALWAYS, never, token(token::BREAK)),
    keyword(
        "buffer",
        NEVER,
        (430, 310),
        storage_buffers,
        token(token::BUFFER),
    ),
    keyword("bvec2", ALWAYS, ALWAYS, never, ty(Type::BVEC2)),
    keyword("bvec3", ALWAYS, ALWAYS, never, ty(Type::BVEC3)),
    keyword("bvec4", ALWAYS, ALWAYS, never, ty(Type::BVEC4)),
    keyword("case", (130, 300), (130, 300), never, token(token::CASE)),
    keyword("cast", (110, 100), NEVER, never, token(token::CAST)),
    keyword(
        "centroid",
        (120, 300),
        (120, 300),
        never,
        token(token::CENTROID),
    ),
    keyword("class", (110, 100), NEVER, never, token(token::CLASS)),
    keyword(
        "coherent",
        (420, 300),
        (420, 310),
        memory,
        token(token::COHERENT),
    ),
    keyword("common", (130, 300), NEVER, never, token(token::COMMON)),
    keyword("const", ALWAYS, ALWAYS, never, token(token::CONST_TOK)),
    keyword("continue", ALWAYS, ALWAYS, never, token(token::CONTINUE)),
    keyword(
        "default",
        (110, 100),
        (130, 300),
        never,
        token(token::DEFAULT),
    ),
    keyword("discard", ALWAYS, ALWAYS, never, token(token::DISCARD)),
    keyword("dmat2", (110, 100), (400, 0), doubles, ty(Type::DMAT2)),
    keyword("dmat2x2", (110, 100), (400, 0), doubles, ty(Type::DMAT2)),
    keyword("dmat2x3", (110, 100), (400, 0), doubles, ty(Type::DMAT2X3)),
    keyword("dmat2x4", (110, 100), (400, 0), doubles, ty(Type::DMAT2X4)),
    keyword("dmat3", (110, 100), (400, 0), doubles, ty(Type::DMAT3)),
    keyword("dmat3x2", (110, 100), (400, 0), doubles, ty(Type::DMAT3X2)),
    keyword("dmat3x3", (110, 100), (400, 0), doubles, ty(Type::DMAT3)),
    keyword("dmat3x4", (110, 100), (400, 0), doubles, ty(Type::DMAT3X4)),
    keyword("dmat4", (110, 100), (400, 0), doubles, ty(Type::DMAT4)),
    keyword("dmat4x2", (110, 100), (400, 0), doubles, ty(Type::DMAT4X2)),
    keyword("dmat4x3", (110, 100), (400, 0), doubles, ty(Type::DMAT4X3)),
    keyword("dmat4x4", (110, 100), (400, 0), doubles, ty(Type::DMAT4)),
    keyword("do", ALWAYS, ALWAYS, never, token(token::DO)),
    keyword("double", (130, 100), (130, 300), doubles, ty(Type::DOUBLE)),
    keyword("dvec2", (110, 100), (400, 0), doubles, ty(Type::DVEC2)),
    keyword("dvec3", (110, 100), (400, 0), doubles, ty(Type::DVEC3)),
    keyword("dvec4", (110, 100), (400, 0), doubles, ty(Type::DVEC4)),
    keyword("else", ALWAYS, ALWAYS, never, token(token::ELSE)),
    keyword("enum", (110, 100), NEVER, never, token(token::ENUM)),
    keyword("extern", (110, 100), NEVER, never, token(token::EXTERN)),
    keyword("external", (110, 100), NEVER, never, token(token::EXTERNAL)),
    keyword("false", ALWAYS, ALWAYS, never, Meaning::Bool(false)),
    keyword("filter", (130, 300), NEVER, never, token(token::FILTER)),
    keyword("fixed", (110, 100), NEVER, never, token(token::FIXED_TOK)),
    keyword("flat", (130, 100), (130, 300), never, token(token::FLAT)),
    keyword("float", ALWAYS, ALWAYS, never, ty(Type::FLOAT)),
    keyword("for", ALWAYS, ALWAYS, never, token(token::FOR)),
    keyword("fvec2", (110, 100), NEVER, never, token(token::FVEC2)),
    keyword("fvec3", (110, 100), NEVER, never, token(token::FVEC3)),
    keyword("fvec4", (110, 100), NEVER, never, token(token::FVEC4)),
    keyword("goto", (110, 100), NEVER, never, token(token::GOTO)),
    keyword("half", (110, 100), NEVER, never, token(token::HALF)),
    keyword("highp", (120, 100), (130, 100), never, token(token::HIGHP)),
    keyword("hvec2", (110, 100), NEVER, never, token(token::HVEC2)),
    keyword("hvec3", (110, 100), NEVER, never, token(token::HVEC3)),
    keyword("hvec4", (110, 100), NEVER, never, token(token::HVEC4)),
    keyword("i64vec2", NEVER, NEVER, int64, ty(Type::I64VEC2)),
    keyword("i64vec3", NEVER, NEVER, int64, ty(Type::I64VEC3)),
    keyword("i64vec4", NEVER, NEVER, int64, ty(Type::I64VEC4)),
    keyword("if", ALWAYS, ALWAYS, never, token(token::IF)),
    keyword("iimage1D", (130, 300), (420, 0), images, ty(Type::IIMAGE1D)),
    keyword(
        "iimage1DArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IIMAGE1DARRAY),
    ),
    keyword(
        "iimage2D",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IIMAGE2D),
    ),
    keyword(
        "iimage2DArray",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IIMAGE2DARRAY),
    ),
    keyword(
        "iimage2DMS",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IIMAGE2DMS),
    ),
    keyword(
        "iimage2DMSArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IIMAGE2DMSARRAY),
    ),
    keyword(
        "iimage2DRect",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IIMAGE2DRECT),
    ),
    keyword(
        "iimage3D",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IIMAGE3D),
    ),
    keyword(
        "iimageBuffer",
        (130, 300),
        (420, 320),
        image_buffers,
        ty(Type::IIMAGEBUFFER),
    ),
    keyword(
        "iimageCube",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IIMAGECUBE),
    ),
    keyword(
        "iimageCubeArray",
        (130, 300),
        (420, 320),
        image_cube_arrays,
        ty(Type::IIMAGECUBEARRAY),
    ),
    keyword("image1D", (130, 300), (420, 0), images, ty(Type::IMAGE1D)),
    keyword(
        "image1DArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IMAGE1DARRAY),
    ),
    keyword(
        "image1DArrayShadow",
        (130, 300),
        NEVER,
        never,
        token(token::IMAGE1DARRAYSHADOW),
    ),
    keyword(
        "image1DShadow",
        (130, 300),
        NEVER,
        never,
        token(token::IMAGE1DSHADOW),
    ),
    keyword("image2D", (130, 300), (420, 310), images, ty(Type::IMAGE2D)),
    keyword(
        "image2DArray",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IMAGE2DARRAY),
    ),
    keyword(
        "image2DArrayShadow",
        (130, 300),
        NEVER,
        never,
        token(token::IMAGE2DARRAYSHADOW),
    ),
    keyword(
        "image2DMS",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IMAGE2DMS),
    ),
    keyword(
        "image2DMSArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IMAGE2DMSARRAY),
    ),
    keyword(
        "image2DRect",
        (130, 300),
        (420, 0),
        images,
        ty(Type::IMAGE2DRECT),
    ),
    keyword(
        "image2DShadow",
        (130, 300),
        NEVER,
        never,
        token(token::IMAGE2DSHADOW),
    ),
    keyword("image3D", (130, 300), (420, 310), images, ty(Type::IMAGE3D)),
    keyword(
        "imageBuffer",
        (130, 300),
        (420, 320),
        image_buffers,
        ty(Type::IMAGEBUFFER),
    ),
    keyword(
        "imageCube",
        (130, 300),
        (420, 310),
        images,
        ty(Type::IMAGECUBE),
    ),
    keyword(
        "imageCubeArray",
        (130, 300),
        (420, 320),
        image_cube_arrays,
        ty(Type::IMAGECUBEARRAY),
    ),
    keyword("in", ALWAYS, ALWAYS, never, token(token::IN_TOK)),
    keyword("inline", (110, 100), NEVER, never, token(token::INLINE_TOK)),
    keyword("inout", ALWAYS, ALWAYS, never, token(token::INOUT_TOK)),
    keyword("input", (110, 100), NEVER, never, token(token::INPUT_TOK)),
    keyword("int", ALWAYS, ALWAYS, never, ty(Type::INT)),
    keyword("int64_t", NEVER, NEVER, int64, ty(Type::INT64_T)),
    keyword(
        "interface",
        (110, 100),
        NEVER,
        never,
        token(token::INTERFACE),
    ),
    keyword(
        "invariant",
        (120, 100),
        (120, 100),
        never,
        token(token::INVARIANT),
    ),
    keyword(
        "isampler1D",
        (130, 300),
        (130, 0),
        never,
        ty(Type::ISAMPLER1D),
    ),
    keyword(
        "isampler1DArray",
        (130, 300),
        (130, 0),
        never,
        ty(Type::ISAMPLER1DARRAY),
    ),
    keyword(
        "isampler2D",
        (130, 300),
        (130, 300),
        never,
        ty(Type::ISAMPLER2D),
    ),
    keyword(
        "isampler2DArray",
        (130, 300),
        (130, 300),
        never,
        ty(Type::ISAMPLER2DARRAY),
    ),
    keyword(
        "isampler2DMS",
        (150, 300),
        (150, 310),
        multisample,
        ty(Type::ISAMPLER2DMS),
    ),
    keyword(
        "isampler2DMSArray",
        (150, 300),
        (150, 320),
        multisample_arrays,
        ty(Type::ISAMPLER2DMSARRAY),
    ),
    keyword(
        "isampler2DRect",
        (140, 300),
        (140, 0),
        never,
        ty(Type::ISAMPLER2DRECT),
    ),
    keyword(
        "isampler3D",
        (130, 300),
        (130, 300),
        never,
        ty(Type::ISAMPLER3D),
    ),
    keyword(
        "isamplerBuffer",
        (140, 300),
        (140, 320),
        texture_buffers,
        ty(Type::ISAMPLERBUFFER),
    ),
    keyword(
        "isamplerCube",
        (130, 300),
        (130, 300),
        never,
        ty(Type::ISAMPLERCUBE),
    ),
    keyword(
        "isamplerCubeArray",
        (400, 310),
        (400, 320),
        cube_arrays,
        ty(Type::ISAMPLERCUBEARRAY),
    ),
    keyword("ivec2", ALWAYS, ALWAYS, never, ty(Type::IVEC2)),
    keyword("ivec3", ALWAYS, ALWAYS, never, ty(Type::IVEC3)),
    keyword("ivec4", ALWAYS, ALWAYS, never, ty(Type::IVEC4)),
    keyword(
        "layout",
        NEVER,
        (140, 300),
        layout,
        token(token::LAYOUT_TOK),
    ),
    keyword("long", (110, 100), NEVER, never, token(token::LONG_TOK)),
    keyword("lowp", (120, 100), (130, 100), never, token(token::LOWP)),
    keyword("mat2", ALWAYS, ALWAYS, never, ty(Type::MAT2)),
    keyword("mat2x2", (120, 300), (120, 300), never, ty(Type::MAT2)),
    keyword("mat2x3", (120, 300), (120, 300), never, ty(Type::MAT2X3)),
    keyword("mat2x4", (120, 300), (120, 300), never, ty(Type::MAT2X4)),
    keyword("mat3", ALWAYS, ALWAYS, never, ty(Type::MAT3)),
    keyword("mat3x2", (120, 300), (120, 300), never, ty(Type::MAT3X2)),
    keyword("mat3x3", (120, 300), (120, 300), never, ty(Type::MAT3)),
    keyword("mat3x4", (120, 300), (120, 300), never, ty(Type::MAT3X4)),
    keyword("mat4", ALWAYS, ALWAYS, never, ty(Type::MAT4)),
    keyword("mat4x2", (120, 300), (120, 300), never, ty(Type::MAT4X2)),
    keyword("mat4x3", (120, 300), (120, 300), never, ty(Type::MAT4X3)),
    keyword("mat4x4", (120, 300), (120, 300), never, ty(Type::MAT4)),
    keyword(
        "mediump",
        (120, 100),
        (130, 100),
        never,
        token(token::MEDIUMP),
    ),
    keyword(
        "namespace",
        (110, 100),
        NEVER,
        never,
        token(token::NAMESPACE),
    ),
    keyword("noinline", (110, 100), NEVER, never, token(token::NOINLINE)),
    keyword(
        "noperspective",
        (130, 300),
        (130, 0),
        never,
        token(token::NOPERSPECTIVE),
    ),
    keyword("out", ALWAYS, ALWAYS, never, token(token::OUT_TOK)),
    keyword("output", (110, 100), NEVER, never, token(token::OUTPUT)),
    keyword(
        "packed",
        (110, 100),
        (140, 300),
        uniform_buffers,
        token(token::PACKED_TOK),
    ),
    keyword(
        "partition",
        (130, 300),
        NEVER,
        never,
        token(token::PARTITION),
    ),
    keyword(
        "patch",
        (0, 300),
        (400, 320),
        tessellation,
        token(token::PATCH),
    ),
    keyword(
        "precise",
        (400, 310),
        (400, 320),
        gpu_shader5,
        token(token::PRECISE),
    ),
    keyword(
        "precision",
        (120, 100),
        (130, 100),
        never,
        token(token::PRECISION),
    ),
    keyword("public", (110, 100), NEVER, never, token(token::PUBLIC_TOK)),
    keyword(
        "readonly",
        (420, 300),
        (420, 310),
        memory,
        token(token::READONLY),
    ),
    keyword("resource", (420, 300), NEVER, never, token(token::RESOURCE)),
    keyword(
        "restrict",
        (420, 300),
        (420, 310),
        memory,
        token(token::RESTRICT),
    ),
    keyword("return", ALWAYS, ALWAYS, never, token(token::RETURN)),
    keyword(
        "row_major",
        (130, 0),
        (140, 0),
        desktop_uniform_buffers,
        token(token::ROW_MAJOR),
    ),
    keyword(
        "sample",
        (400, 300),
        (400, 320),
        samples,
        token(token::SAMPLE),
    ),
    keyword(
        "sampler1D",
        (0, 300),
        NEVER,
        before_es3,
        ty(Type::SAMPLER1D),
    ),
    keyword(
        "sampler1DArray",
        (130, 300),
        (130, 0),
        never,
        ty(Type::SAMPLER1DARRAY),
    ),
    keyword(
        "sampler1DArrayShadow",
        (130, 300),
        (130, 0),
        never,
        ty(Type::SAMPLER1DARRAYSHADOW),
    ),
    keyword(
        "sampler1DShadow",
        (0, 300),
        NEVER,
        before_es3,
        ty(Type::SAMPLER1DSHADOW),
    ),
    keyword("sampler2D", ALWAYS, ALWAYS, never, ty(Type::SAMPLER2D)),
    keyword(
        "sampler2DArray",
        (130, 300),
        (130, 300),
        never,
        ty(Type::SAMPLER2DARRAY),
    ),
    keyword(
        "sampler2DArrayShadow",
        (130, 300),
        (130, 300),
        never,
        ty(Type::SAMPLER2DARRAYSHADOW),
    ),
    keyword(
        "sampler2DMS",
        (150, 300),
        (150, 310),
        multisample,
        ty(Type::SAMPLER2DMS),
    ),
    keyword(
        "sampler2DMSArray",
        (150, 300),
        (150, 320),
        multisample_arrays,
        ty(Type::SAMPLER2DMSARRAY),
    ),
    keyword(
        "sampler2DRect",
        (110, 100),
        NEVER,
        rectangles,
        ty(Type::SAMPLER2DRECT),
    ),
    keyword(
        "sampler2DRectShadow",
        (110, 100),
        NEVER,
        rectangles,
        ty(Type::SAMPLER2DRECTSHADOW),
    ),
    keyword(
        "sampler2DShadow",
        ALWAYS,
        ALWAYS,
        never,
        ty(Type::SAMPLER2DSHADOW),
    ),
    keyword("sampler3D", ALWAYS, ALWAYS, never, ty(Type::SAMPLER3D)),
    keyword(
        "sampler3DRect",
        (110, 100),
        NEVER,
        never,
        token(token::SAMPLER3DRECT),
    ),
    keyword(
        "samplerBuffer",
        (130, 300),
        (140, 320),
        texture_buffers,
        ty(Type::SAMPLERBUFFER),
    ),
    keyword("samplerCube", ALWAYS, ALWAYS, never, ty(Type::SAMPLERCUBE)),
    keyword(
        "samplerCubeArray",
        (400, 310),
        (400, 320),
        cube_arrays,
        ty(Type::SAMPLERCUBEARRAY),
    ),
    keyword(
        "samplerCubeArrayShadow",
        (400, 310),
        (400, 320),
        cube_arrays,
        ty(Type::SAMPLERCUBEARRAYSHADOW),
    ),
    keyword(
        "samplerCubeShadow",
        (130, 300),
        (130, 300),
        never,
        ty(Type::SAMPLERCUBESHADOW),
    ),
    keyword(
        "samplerExternalOES",
        NEVER,
        NEVER,
        external_images,
        ty(Type::SAMPLEREXTERNALOES),
    ),
    keyword(
        "shared",
        (430, 310),
        (430, 310),
        compute,
        token(token::SHARED),
    ),
    keyword("short", (110, 100), NEVER, never, token(token::SHORT_TOK)),
    keyword("sizeof", (110, 100), NEVER, never, token(token::SIZEOF)),
    keyword(
        "smooth",
        (130, 300),
        (130, 300),
        never,
        token(token::SMOOTH),
    ),
    keyword("static", (110, 100), NEVER, never, token(token::STATIC)),
    keyword("struct", ALWAYS, ALWAYS, never, token(token::STRUCT)),
    keyword(
        "subroutine",
        (400, 300),
        (400, 0),
        subroutines,
        token(token::SUBROUTINE),
    ),
    keyword("superp", (130, 100), NEVER, never, token(token::SUPERP)),
    keyword(
        "switch",
        (110, 100),
        (130, 300),
        never,
        token(token::SWITCH),
    ),
    keyword("template", (110, 100), NEVER, never, token(token::TEMPLATE)),
    keyword("this", (110, 100), NEVER, never, token(token::THIS)),
    keyword("true", ALWAYS, ALWAYS, never, Meaning::Bool(true)),
    keyword("typedef", (110, 100), NEVER, never, token(token::TYPEDEF)),
    keyword("u64vec2", NEVER, NEVER, int64, ty(Type::U64VEC2)),
    keyword("u64vec3", NEVER, NEVER, int64, ty(Type::U64VEC3)),
    keyword("u64vec4", NEVER, NEVER, int64, ty(Type::U64VEC4)),
    keyword("uimage1D", (130, 300), (420, 0), images, ty(Type::UIMAGE1D)),
    keyword(
        "uimage1DArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::UIMAGE1DARRAY),
    ),
    keyword(
        "uimage2D",
        (130, 300),
        (420, 310),
        images,
        ty(Type::UIMAGE2D),
    ),
    keyword(
        "uimage2DArray",
        (130, 300),
        (420, 310),
        images,
        ty(Type::UIMAGE2DARRAY),
    ),
    keyword(
        "uimage2DMS",
        (130, 300),
        (420, 0),
        images,
        ty(Type::UIMAGE2DMS),
    ),
    keyword(
        "uimage2DMSArray",
        (130, 300),
        (420, 0),
        images,
        ty(Type::UIMAGE2DMSARRAY),
    ),
    keyword(
        "uimage2DRect",
        (130, 300),
        (420, 0),
        images,
        ty(Type::UIMAGE2DRECT),
    ),
    keyword(
        "uimage3D",
        (130, 300),
        (420, 310),
        images,
        ty(Type::UIMAGE3D),
    ),
    keyword(
        "uimageBuffer",
        (130, 300),
        (420, 320),
        image_buffers,
        ty(Type::UIMAGEBUFFER),
    ),
    keyword(
        "uimageCube",
        (130, 300),
        (420, 310),
        images,
        ty(Type::UIMAGECUBE),
    ),
    keyword(
        "uimageCubeArray",
        (130, 300),
        (420, 320),
        image_cube_arrays,
        ty(Type::UIMAGECUBEARRAY),
    ),
    keyword("uint", (130, 300), (130, 300), never, ty(Type::UINT)),
    keyword("uint64_t", NEVER, NEVER, int64, ty(Type::UINT64_T)),
    keyword("uniform", ALWAYS, ALWAYS, never, token(token::UNIFORM)),
    keyword("union", (110, 100), NEVER, never, token(token::UNION)),
    keyword("unsigned", (110, 100), NEVER, never, token(token::UNSIGNED)),
    keyword(
        "usampler1D",
        (130, 300),
        (130, 0),
        never,
        ty(Type::USAMPLER1D),
    ),
    keyword(
        "usampler1DArray",
        (130, 300),
        (130, 0),
        never,
        ty(Type::USAMPLER1DARRAY),
    ),
    keyword(
        "usampler2D",
        (130, 300),
        (130, 300),
        never,
        ty(Type::USAMPLER2D),
    ),
    keyword(
        "usampler2DArray",
        (130, 300),
        (130, 300),
        never,
        ty(Type::USAMPLER2DARRAY),
    ),
    keyword(
        "usampler2DMS",
        (150, 300),
        (150, 310),
        multisample,
        ty(Type::USAMPLER2DMS),
    ),
    keyword(
        "usampler2DMSArray",
        (150, 300),
        (150, 320),
        multisample_arrays,
        ty(Type::USAMPLER2DMSARRAY),
    ),
    keyword(
        "usampler2DRect",
        (140, 300),
        (140, 0),
        never,
        ty(Type::USAMPLER2DRECT),
    ),
    keyword(
        "usampler3D",
        (130, 300),
        (130, 300),
        never,
        ty(Type::USAMPLER3D),
    ),
    keyword(
        "usamplerBuffer",
        (140, 300),
        (140, 320),
        texture_buffers,
        ty(Type::USAMPLERBUFFER),
    ),
    keyword(
        "usamplerCube",
        (130, 300),
        (130, 300),
        never,
        ty(Type::USAMPLERCUBE),
    ),
    keyword(
        "usamplerCubeArray",
        (400, 310),
        (400, 320),
        cube_arrays,
        ty(Type::USAMPLERCUBEARRAY),
    ),
    keyword("using", (110, 100), NEVER, never, token(token::USING)),
    keyword("uvec2", (130, 300), (130, 300), never, ty(Type::UVEC2)),
    keyword("uvec3", (130, 300), (130, 300), never, ty(Type::UVEC3)),
    keyword("uvec4", (130, 300), (130, 300), never, ty(Type::UVEC4)),
    keyword(
        "varying",
        (0, 300),
        NEVER,
        before_es3,
        token(token::VARYING),
    ),
    keyword("vec2", ALWAYS, ALWAYS, never, ty(Type::VEC2)),
    keyword("vec3", ALWAYS, ALWAYS, never, ty(Type::VEC3)),
    keyword("vec4", ALWAYS, ALWAYS, never, ty(Type::VEC4)),
    keyword("void", ALWAYS, ALWAYS, never, token(token::VOID_TOK)),
    keyword(
        "volatile",
        (110, 100),
        (420, 310),
        memory,
        token(token::VOLATILE),
    ),
    keyword("while", ALWAYS, ALWAYS, never, token(token::WHILE)),
    keyword(
        "writeonly",
        (420, 300),
        (420, 310),
        memory,
        token(token::WRITEONLY),
    ),
];

#[cfg(test)]
mod tests {
    use super::KEYWORDS;

    #[test]
    fn keywords_are_sorted() {
        assert!(KEYWORDS.is_sorted_by_key(|keyword| keyword.name));
    }
}
