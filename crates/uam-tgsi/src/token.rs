// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.
// Copyright 2009-2010 VMware, Inc.

use uam_types::{Stage, named_enum, numbered_enum};

use crate::{Format, Opcode};

named_enum! {
    /// Where a register is.
    #[doc(alias = "tgsi_file_type")]
    #[derive(Default)]
    pub enum File {
        #[default]
        Null = "NULL",
        Constant = "CONST",
        Input = "IN",
        Output = "OUT",
        Temporary = "TEMP",
        Sampler = "SAMP",
        Address = "ADDR",
        Immediate = "IMM",
        SystemValue = "SV",
        Image = "IMAGE",
        SamplerView = "SVIEW",
        Buffer = "BUFFER",
        Memory = "MEMORY",
        ConstBuf = "CONSTBUF",
        HwAtomic = "HWATOMIC",
    }
}

named_enum! {
    #[doc(alias = "tgsi_interpolate_mode")]
    #[derive(Default)]
    pub enum Interpolate {
        #[default]
        Constant = "CONSTANT",
        Linear = "LINEAR",
        Perspective = "PERSPECTIVE",
        Color = "COLOR",
    }
}

named_enum! {
    #[doc(alias = "tgsi_interpolate_loc")]
    #[derive(Default)]
    pub enum InterpolateLoc {
        #[default]
        Center = "CENTER",
        Centroid = "CENTROID",
        Sample = "SAMPLE",
    }
}

named_enum! {
    #[doc(alias = "tgsi_memory_type")]
    #[derive(Default)]
    pub enum MemoryType {
        #[default]
        Global = "GLOBAL",
        Shared = "SHARED",
        Private = "PRIVATE",
        Input = "INPUT",
    }
}

named_enum! {
    #[doc(alias = "tgsi_semantic")]
    #[derive(Default)]
    pub enum Semantic {
        #[default]
        Position = "POSITION",
        Color = "COLOR",
        BColor = "BCOLOR",
        Fog = "FOG",
        PSize = "PSIZE",
        Generic = "GENERIC",
        Normal = "NORMAL",
        Face = "FACE",
        EdgeFlag = "EDGEFLAG",
        PrimId = "PRIM_ID",
        InstanceId = "INSTANCEID",
        VertexId = "VERTEXID",
        Stencil = "STENCIL",
        ClipDist = "CLIPDIST",
        ClipVertex = "CLIPVERTEX",
        GridSize = "GRID_SIZE",
        BlockId = "BLOCK_ID",
        BlockSize = "BLOCK_SIZE",
        ThreadId = "THREAD_ID",
        TexCoord = "TEXCOORD",
        PCoord = "PCOORD",
        ViewportIndex = "VIEWPORT_INDEX",
        Layer = "LAYER",
        SampleId = "SAMPLEID",
        SamplePos = "SAMPLEPOS",
        SampleMask = "SAMPLEMASK",
        InvocationId = "INVOCATIONID",
        VertexIdNoBase = "VERTEXID_NOBASE",
        BaseVertex = "BASEVERTEX",
        Patch = "PATCH",
        TessCoord = "TESSCOORD",
        TessOuter = "TESSOUTER",
        TessInner = "TESSINNER",
        VerticesIn = "VERTICESIN",
        HelperInvocation = "HELPER_INVOCATION",
        BaseInstance = "BASEINSTANCE",
        DrawId = "DRAWID",
        WorkDim = "WORK_DIM",
        SubgroupSize = "SUBGROUP_SIZE",
        SubgroupInvocation = "SUBGROUP_INVOCATION",
        SubgroupEqMask = "SUBGROUP_EQ_MASK",
        SubgroupGeMask = "SUBGROUP_GE_MASK",
        SubgroupGtMask = "SUBGROUP_GT_MASK",
        SubgroupLeMask = "SUBGROUP_LE_MASK",
        SubgroupLtMask = "SUBGROUP_LT_MASK",
        ViewportMask = "VIEWPORT_MASK",
    }
}

named_enum! {
    #[doc(alias = "tgsi_return_type")]
    pub enum ReturnType {
        Unorm = "UNORM",
        Snorm = "SNORM",
        Sint = "SINT",
        Uint = "UINT",
        Float = "FLOAT",
        Unknown = "UNKNOWN",
    }
}

named_enum! {
    #[doc(alias = "tgsi_imm_type")]
    pub enum ImmediateType {
        Float32 = "FLT32",
        Uint32 = "UINT32",
        Int32 = "INT32",
        Float64 = "FLT64",
        Uint64 = "UINT64",
        Int64 = "INT64",
    }
}

named_enum! {
    #[doc(alias = "tgsi_property_name")]
    pub enum Property {
        GsInputPrim = "GS_INPUT_PRIMITIVE",
        GsOutputPrim = "GS_OUTPUT_PRIMITIVE",
        GsMaxOutputVertices = "GS_MAX_OUTPUT_VERTICES",
        FsCoordOrigin = "FS_COORD_ORIGIN",
        FsCoordPixelCenter = "FS_COORD_PIXEL_CENTER",
        FsColor0WritesAllCbufs = "FS_COLOR0_WRITES_ALL_CBUFS",
        FsDepthLayout = "FS_DEPTH_LAYOUT",
        VsProhibitUcps = "VS_PROHIBIT_UCPS",
        GsInvocations = "GS_INVOCATIONS",
        VsWindowSpacePosition = "VS_WINDOW_SPACE_POSITION",
        TcsVerticesOut = "TCS_VERTICES_OUT",
        TesPrimMode = "TES_PRIM_MODE",
        TesSpacing = "TES_SPACING",
        TesVertexOrderCw = "TES_VERTEX_ORDER_CW",
        TesPointMode = "TES_POINT_MODE",
        NumClipdistEnabled = "NUM_CLIPDIST_ENABLED",
        NumCulldistEnabled = "NUM_CULLDIST_ENABLED",
        FsEarlyDepthStencil = "FS_EARLY_DEPTH_STENCIL",
        FsPostDepthCoverage = "FS_POST_DEPTH_COVERAGE",
        NextShader = "NEXT_SHADER",
        CsFixedBlockWidth = "CS_FIXED_BLOCK_WIDTH",
        CsFixedBlockHeight = "CS_FIXED_BLOCK_HEIGHT",
        CsFixedBlockDepth = "CS_FIXED_BLOCK_DEPTH",
        MulZeroWins = "MUL_ZERO_WINS",
        LayerViewportRelative = "LAYER_VIEWPORT_RELATIVE",
    }
}

named_enum! {
    #[doc(alias = "pipe_prim_type")]
    pub enum Primitive {
        Points = "POINTS",
        Lines = "LINES",
        LineLoop = "LINE_LOOP",
        LineStrip = "LINE_STRIP",
        Triangles = "TRIANGLES",
        TriangleStrip = "TRIANGLE_STRIP",
        TriangleFan = "TRIANGLE_FAN",
        Quads = "QUADS",
        QuadStrip = "QUAD_STRIP",
        Polygon = "POLYGON",
        LinesAdjacency = "LINES_ADJACENCY",
        LineStripAdjacency = "LINE_STRIP_ADJACENCY",
        TrianglesAdjacency = "TRIANGLES_ADJACENCY",
        TriangleStripAdjacency = "TRIANGLE_STRIP_ADJACENCY",
        Patches = "PATCHES",
    }
}

named_enum! {
    #[doc(alias = "tgsi_fs_coord_origin")]
    pub enum CoordOrigin { UpperLeft = "UPPER_LEFT", LowerLeft = "LOWER_LEFT" }
}

named_enum! {
    #[doc(alias = "tgsi_fs_coord_pixcenter")]
    pub enum PixelCenter { HalfInteger = "HALF_INTEGER", Integer = "INTEGER" }
}

numbered_enum! {
    #[doc(alias = "tgsi_fs_depth_layout")]
    pub enum DepthLayout { None, Any, Greater, Less, Unchanged }
}

named_enum! {
    /// What a texture instruction reads.
    #[doc(alias = "tgsi_texture_type")]
    #[derive(Default)]
    pub enum Target {
        #[default]
        Buffer = "BUFFER",
        D1 = "1D",
        D2 = "2D",
        D3 = "3D",
        Cube = "CUBE",
        Rect = "RECT",
        Shadow1D = "SHADOW1D",
        Shadow2D = "SHADOW2D",
        ShadowRect = "SHADOWRECT",
        D1Array = "1D_ARRAY",
        D2Array = "2D_ARRAY",
        Shadow1DArray = "SHADOW1D_ARRAY",
        Shadow2DArray = "SHADOW2D_ARRAY",
        ShadowCube = "SHADOWCUBE",
        D2Msaa = "2D_MSAA",
        D2ArrayMsaa = "2D_ARRAY_MSAA",
        CubeArray = "CUBEARRAY",
        ShadowCubeArray = "SHADOWCUBEARRAY",
        Unknown = "UNKNOWN",
    }
}

/// Bits of a write mask or usage mask.
pub mod mask {
    pub const NONE: u8 = 0;
    pub const X: u8 = 1;
    pub const Y: u8 = 2;
    pub const Z: u8 = 4;
    pub const W: u8 = 8;
    pub const XY: u8 = X | Y;
    pub const XYZ: u8 = X | Y | Z;
    pub const XYZW: u8 = X | Y | Z | W;
}

/// Bits of [`Memory::qualifier`].
pub mod memory {
    pub const COHERENT: u8 = 1 << 0;
    pub const RESTRICT: u8 = 1 << 1;
    pub const VOLATILE: u8 = 1 << 2;
    pub const STREAM_CACHE_POLICY: u8 = 1 << 3;
}

/// Bits of the operand of `MEMBAR`.
pub mod membar {
    pub const SHADER_BUFFER: u32 = 1 << 0;
    pub const ATOMIC_BUFFER: u32 = 1 << 1;
    pub const SHADER_IMAGE: u32 = 1 << 2;
    pub const SHARED: u32 = 1 << 3;
    pub const THREAD_GROUP: u32 = 1 << 4;
}

/// Bits of [`Interp::cylindrical_wrap`].
pub mod cylindrical_wrap {
    pub const X: u8 = 1 << 0;
    pub const Y: u8 = 1 << 1;
    pub const Z: u8 = 1 << 2;
    pub const W: u8 = 1 << 3;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub stage: Stage,
    pub tokens: Vec<Token>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Declaration(Declaration),
    Immediate(Immediate),
    Instruction(Instruction),
    Property(Property, u32),
}

#[doc(alias = "tgsi_full_declaration")]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declaration {
    pub file: File,
    pub usage_mask: u8,
    /// First and last index.
    pub range: (u16, u16),
    /// The index of the constant buffer.
    pub dimension: Option<u16>,
    pub interp: Option<Interp>,
    pub semantic: Option<SemanticIndex>,
    /// Only for [`File::Image`].
    pub image: Option<Image>,
    /// Only for [`File::SamplerView`].
    pub sampler_view: Option<SamplerView>,
    pub array_id: Option<u16>,
    pub invariant: bool,
    pub local: bool,
    pub atomic: bool,
    pub memory_type: MemoryType,
}

impl Declaration {
    /// The semantic name, also for registers that have none.
    pub fn semantic_name(&self) -> Semantic {
        self.semantic.map_or(Semantic::Position, |s| s.name)
    }
}

#[doc(alias = "tgsi_declaration_interp")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interp {
    pub mode: Interpolate,
    pub location: InterpolateLoc,
    pub cylindrical_wrap: u8,
}

#[doc(alias = "tgsi_declaration_semantic")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SemanticIndex {
    pub name: Semantic,
    pub index: u16,
    /// The vertex stream of each component.
    pub streams: [u8; 4],
}

#[doc(alias = "tgsi_declaration_image")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub resource: Target,
    pub raw: bool,
    pub writable: bool,
    pub format: Format,
}

#[doc(alias = "tgsi_declaration_sampler_view")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SamplerView {
    pub resource: Target,
    pub return_types: [ReturnType; 4],
}

/// Four 32-bit words, or two 64-bit numbers with the low word first.
#[doc(alias = "tgsi_full_immediate")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Immediate {
    pub ty: ImmediateType,
    pub words: [u32; 4],
}

#[doc(alias = "tgsi_full_instruction")]
#[derive(Clone, Debug, PartialEq)]
pub struct Instruction {
    pub opcode: Opcode,
    pub saturate: bool,
    pub precise: bool,
    pub label: Option<u32>,
    pub texture: Option<Texture>,
    pub memory: Option<Memory>,
    pub dst: Vec<Dst>,
    pub src: Vec<Src>,
}

impl Instruction {
    #[doc(alias = "tgsi_default_full_instruction")]
    pub fn new(opcode: Opcode) -> Self {
        Self {
            opcode,
            saturate: false,
            precise: false,
            label: None,
            texture: None,
            memory: None,
            dst: Vec::new(),
            src: Vec::new(),
        }
    }
}

#[doc(alias = "tgsi_instruction_texture")]
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub target: Target,
    pub return_type: ReturnType,
    pub offsets: Vec<TextureOffset>,
}

#[doc(alias = "tgsi_texture_offset")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureOffset {
    pub file: File,
    pub index: i16,
    /// Component numbers.
    pub swizzle: [u8; 3],
}

#[doc(alias = "tgsi_instruction_memory")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// Bits from [`memory`].
    pub qualifier: u8,
    pub target: Target,
    pub format: Format,
}

#[doc(alias = "tgsi_full_dst_register")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dst {
    pub file: File,
    pub index: i16,
    /// Bits from [`mask`].
    pub write_mask: u8,
    pub indirect: Option<Indirect>,
    pub dimension: Option<Dimension>,
}

#[doc(alias = "tgsi_full_src_register")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Src {
    pub file: File,
    pub index: i16,
    /// Component numbers.
    pub swizzle: [u8; 4],
    pub absolute: bool,
    pub negate: bool,
    pub indirect: Option<Indirect>,
    pub dimension: Option<Dimension>,
}

/// The register whose value is added to an index.
#[doc(alias = "tgsi_ind_register")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Indirect {
    pub file: File,
    pub index: i16,
    pub swizzle: u8,
    /// The array that the access stays in, 0 if that is unknown.
    pub array_id: u16,
}

/// The first index of a register with two, for example the number of the constant buffer.
#[doc(alias = "tgsi_dimension")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dimension {
    pub index: i16,
    pub indirect: Option<Indirect>,
}
