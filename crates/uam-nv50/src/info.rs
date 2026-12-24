// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_tgsi::{Primitive, Semantic};
use uam_types::Stage;
use uam_types::text::{Error, List, Result, Writer, number, parse};

/// The number of the GPU in the Switch.
const CHIPSET: u32 = 0x12b;

/// Defines a struct whose fields are written as `name=number`.
macro_rules! info {
    ($(#[$meta:meta])* pub struct $name:ident {
        $($(#[$fmeta:meta])* pub $field:ident: $ty:ty = $text:literal,)*
    }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct $name { $($(#[$fmeta])* pub $field: $ty,)* }

        impl $name {
            fn write(&self, w: &mut Writer) {
                $(self.$field.write(w, $text);)*
            }

            fn read(list: &List<'_>) -> Result<Self> {
                Ok(Self { $($field: Field::read(list, $text)?,)* })
            }
        }
    };
}

trait Field: Sized {
    fn write(&self, w: &mut Writer, name: &str);
    fn read(list: &List<'_>, name: &str) -> Result<Self>;
}

fn text<'a>(list: &List<'a>, name: &str) -> Result<&'a str> {
    list.text(name)
        .ok_or_else(|| Error::new(format_args!("({}) has no {name}", list.kind)))
}

macro_rules! number_fields {
    ($($ty:ty)*) => {$(
        impl Field for $ty {
            fn write(&self, w: &mut Writer, name: &str) {
                w.atom(format_args!("{name}={self}"));
            }

            fn read(list: &List<'_>, name: &str) -> Result<Self> {
                number(text(list, name)?)
            }
        }
    )*};
}

number_fields!(u8 i8 u16 i16 u32);

impl Field for bool {
    fn write(&self, w: &mut Writer, name: &str) {
        u8::from(*self).write(w, name);
    }

    fn read(list: &List<'_>, name: &str) -> Result<Self> {
        Ok(u8::read(list, name)? != 0)
    }
}

/// `None` is written as the number behind the last primitive.
impl Field for Option<Primitive> {
    fn write(&self, w: &mut Writer, name: &str) {
        self.map_or(Primitive::ALL.len() as u8, |primitive| primitive as u8)
            .write(w, name);
    }

    fn read(list: &List<'_>, name: &str) -> Result<Self> {
        Ok(Primitive::from_number(number(text(list, name)?)?))
    }
}

impl<T: Field + Copy + Default, const N: usize> Field for [T; N] {
    fn write(&self, w: &mut Writer, name: &str) {
        for (i, value) in self.iter().enumerate() {
            value.write(w, &format!("{name}[{i}]"));
        }
    }

    fn read(list: &List<'_>, name: &str) -> Result<Self> {
        let mut values = [T::default(); N];
        for (i, value) in values.iter_mut().enumerate() {
            *value = T::read(list, &format!("{name}[{i}]"))?;
        }
        Ok(values)
    }
}

/// An input, an output or a system value.
#[doc(alias = "nv50_ir_varying")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Varying {
    /// The number of the register in TGSI.
    pub id: u8,
    #[doc(alias = "sn")]
    pub semantic: Semantic,
    #[doc(alias = "si")]
    pub semantic_index: u8,
    /// Where each component is, in units of 4 bytes.
    pub slot: [u8; 4],
    pub mask: u8,
    pub linear: bool,
    pub flat: bool,
    pub sc: bool,
    pub centroid: bool,
    pub patch: bool,
    pub regular: bool,
    pub input: bool,
    /// The shader also reads the output.
    pub oread: bool,
}

impl Default for Varying {
    fn default() -> Self {
        Self {
            id: 0,
            semantic: Semantic::Position,
            semantic_index: 0,
            slot: [0; 4],
            mask: 0,
            linear: false,
            flat: false,
            sc: false,
            centroid: false,
            patch: false,
            regular: false,
            input: false,
            oread: false,
        }
    }
}

impl Varying {
    fn flags(&mut self) -> [(&'static str, &mut bool); 8] {
        [
            ("linear", &mut self.linear),
            ("flat", &mut self.flat),
            ("sc", &mut self.sc),
            ("centroid", &mut self.centroid),
            ("patch", &mut self.patch),
            ("regular", &mut self.regular),
            ("input", &mut self.input),
            ("oread", &mut self.oread),
        ]
    }

    fn write(mut self, w: &mut Writer, kind: &str, index: usize) {
        let [a, b, c, d] = self.slot;
        w.line().open(kind).atom(index);
        w.atom(format_args!("id={}", self.id));
        w.atom(format_args!("sn={}", self.semantic as u32));
        w.atom(format_args!("si={}", self.semantic_index));
        w.atom(format_args!("slot={a},{b},{c},{d}"));
        w.atom(format_args!("mask={}", self.mask));
        for (name, flag) in self.flags() {
            if *flag {
                w.atom(name);
            }
        }
        w.close();
    }

    fn read(list: &List<'_>) -> Result<Self> {
        let mut slot = [0; 4];
        let mut slots = text(list, "slot")?.split(',');
        for slot in &mut slot {
            *slot = number(slots.next().unwrap_or_default())?;
        }
        let mut varying = Self {
            id: Field::read(list, "id")?,
            semantic: Semantic::from_number(number(text(list, "sn")?)?)
                .ok_or_else(|| Error::new("unknown semantic"))?,
            semantic_index: Field::read(list, "si")?,
            slot,
            mask: Field::read(list, "mask")?,
            ..Self::default()
        };
        for (name, flag) in varying.flags() {
            *flag = list.atoms().any(|atom| atom == name);
        }
        Ok(varying)
    }
}

info! {
    /// Facts about the finished code.
    pub struct BinInfo {
        /// The highest register, -1 for none.
        pub max_gpr: i16 = "bin.maxGPR",
        pub max_output: i16 = "bin.maxOutput",
        /// The size of local memory in bytes.
        pub tls_space: u32 = "bin.tlsSpace",
        /// The size of shared memory in bytes.
        pub smem_size: u32 = "bin.smemSize",
        pub code_size: u32 = "bin.codeSize",
        pub instructions: u32 = "bin.instructions",
        pub source_rep: u8 = "bin.sourceRep",
        pub num_syms: u16 = "bin.numSyms",
    }
}

info! {
    pub struct VertexProp {
        pub input_mask: [u32; 4] = "prop.vp.inputMask",
        pub uses_draw_parameters: bool = "prop.vp.usesDrawParameters",
    }
}

info! {
    pub struct TessProp {
        pub output_patch_size: u8 = "prop.tp.outputPatchSize",
        pub partitioning: u8 = "prop.tp.partitioning",
        pub winding: i8 = "prop.tp.winding",
        pub domain: Option<Primitive> = "prop.tp.domain",
        pub output_prim: Option<Primitive> = "prop.tp.outputPrim",
    }
}

info! {
    pub struct GeometryProp {
        pub input_prim: Option<Primitive> = "prop.gp.inputPrim",
        pub output_prim: Option<Primitive> = "prop.gp.outputPrim",
        pub instance_count: u32 = "prop.gp.instanceCount",
        pub max_vertices: u32 = "prop.gp.maxVertices",
    }
}

info! {
    pub struct FragmentProp {
        pub num_colour_results: u32 = "prop.fp.numColourResults",
        pub zcull_test_mask: u32 = "prop.fp.zcullTestMask",
        pub has_zcull_test_mask: bool = "prop.fp.hasZcullTestMask",
        pub writes_depth: bool = "prop.fp.writesDepth",
        pub early_frag_tests: bool = "prop.fp.earlyFragTests",
        pub post_depth_coverage: bool = "prop.fp.postDepthCoverage",
        pub separate_frag_data: bool = "prop.fp.separateFragData",
        pub uses_discard: bool = "prop.fp.usesDiscard",
        pub persample_invocation: bool = "prop.fp.persampleInvocation",
        pub uses_sample_mask_in: bool = "prop.fp.usesSampleMaskIn",
        pub reads_framebuffer: bool = "prop.fp.readsFramebuffer",
        pub reads_sample_locations: bool = "prop.fp.readsSampleLocations",
    }
}

info! {
    pub struct ComputeProp {
        pub input_offset: u32 = "prop.cp.inputOffset",
        pub shared_offset: u32 = "prop.cp.sharedOffset",
        pub grid_info_base: u32 = "prop.cp.gridInfoBase",
        pub num_threads: [u16; 3] = "prop.cp.numThreads",
    }
}

info! {
    /// Where the driver puts its own data, and what the program needs from it. An index of 255
    /// stands for an input or output that is not there.
    pub struct IoInfo {
        pub clip_distances: u8 = "io.clipDistances",
        pub cull_distances: u8 = "io.cullDistances",
        pub gen_user_clip: i8 = "io.genUserClip",
        /// The constant buffer of the driver.
        pub aux_cb_slot: u8 = "io.auxCBSlot",
        pub ucp_base: u16 = "io.ucpBase",
        pub draw_info_base: u16 = "io.drawInfoBase",
        pub alpha_ref_base: u16 = "io.alphaRefBase",
        pub point_size: u8 = "io.pointSize",
        pub instance_id: u8 = "io.instanceId",
        pub vertex_id: u8 = "io.vertexId",
        pub edge_flag_in: u8 = "io.edgeFlagIn",
        pub edge_flag_out: u8 = "io.edgeFlagOut",
        pub viewport_id: i8 = "io.viewportId",
        pub frag_depth: u8 = "io.fragDepth",
        pub sample_mask: u8 = "io.sampleMask",
        pub back_face_color: [u8; 2] = "io.backFaceColor",
        /// Bit 0 for reads, bit 1 for writes.
        pub global_access: u8 = "io.globalAccess",
        pub fp64: bool = "io.fp64",
        pub fp64_rcprsq: bool = "io.fp64_rcprsq",
        pub int_divmod: bool = "io.int_divmod",
        pub mul_zero_wins: bool = "io.mul_zero_wins",
        pub layer_viewport_relative: bool = "io.layer_viewport_relative",
        pub nv50_style_surfaces: bool = "io.nv50styleSurfaces",
        pub tex_bind_base: u16 = "io.texBindBase",
        pub fbtex_bind_base: u16 = "io.fbtexBindBase",
        pub su_info_base: u16 = "io.suInfoBase",
        pub bindless_base: u16 = "io.bindlessBase",
        pub buf_info_base: u16 = "io.bufInfoBase",
        pub sample_info_base: u16 = "io.sampleInfoBase",
        pub ms_info_cb_slot: u8 = "io.msInfoCBSlot",
        pub ms_info_base: u16 = "io.msInfoBase",
        pub ubo_info_base: u16 = "io.uboInfoBase",
    }
}

/// What the driver tells the code generator and gets back.
#[doc(alias = "nv50_ir_prog_info")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgInfo {
    pub stage: Stage,
    pub opt_level: u8,
    pub bin: BinInfo,
    #[doc(alias = "sv")]
    pub sys_vals: Vec<Varying>,
    #[doc(alias = "in")]
    pub inputs: Vec<Varying>,
    #[doc(alias = "out")]
    pub outputs: Vec<Varying>,
    pub num_patch_constants: u8,
    pub num_barriers: u8,
    /// The number of immediates in the TGSI program.
    #[doc(alias = "immd.count")]
    pub num_immediates: u16,
    /// The parts for the stages. Only the one of [`stage`](Self::stage) is used.
    #[doc(alias = "prop.vp")]
    pub vertex: VertexProp,
    #[doc(alias = "prop.tp")]
    pub tess: TessProp,
    #[doc(alias = "prop.gp")]
    pub geometry: GeometryProp,
    #[doc(alias = "prop.fp")]
    pub fragment: FragmentProp,
    #[doc(alias = "prop.cp")]
    pub compute: ComputeProp,
    pub io: IoInfo,
    /// The location of each input of a vertex shader, -1 for none. Not in the text form.
    #[doc(alias = "in_locations")]
    pub vertex_locations: Vec<i8>,
}

impl ProgInfo {
    /// The state in front of the code generator. deko3d uses these addresses.
    #[doc(alias = "nv50_ir_init_prog_info")]
    pub fn new(stage: Stage, opt_level: u8) -> Self {
        let resources = match stage {
            Stage::Vertex => 0x010,
            Stage::TessCtrl => 0x1b0,
            Stage::TessEval => 0x350,
            Stage::Geometry => 0x4f0,
            Stage::Fragment => 0x690,
            Stage::Compute => 0x0a0,
        };
        Self {
            stage,
            opt_level,
            bin: BinInfo::default(),
            sys_vals: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            num_patch_constants: 0,
            num_barriers: 0,
            num_immediates: 0,
            vertex: VertexProp::default(),
            tess: TessProp::default(),
            geometry: GeometryProp {
                input_prim: Some(Primitive::Points),
                output_prim: Some(Primitive::Points),
                instance_count: 1,
                max_vertices: 1,
            },
            fragment: FragmentProp::default(),
            compute: ComputeProp {
                num_threads: [1; 3],
                ..ComputeProp::default()
            },
            io: IoInfo {
                aux_cb_slot: 17,
                point_size: 0xff,
                instance_id: 0xff,
                vertex_id: 0xff,
                edge_flag_in: 0xff,
                edge_flag_out: 0xff,
                frag_depth: 0xff,
                sample_mask: 0xff,
                back_face_color: [0xff; 2],
                tex_bind_base: resources,
                fbtex_bind_base: 0x00c,
                buf_info_base: resources + 0x0a0,
                sample_info_base: 0x830,
                ubo_info_base: 0x020,
                ..IoInfo::default()
            },
            vertex_locations: Vec::new(),
        }
    }

    /// The text of the original, in which `(prog_info` stands in front.
    pub fn write(&self) -> String {
        let mut w = Writer::new(1);
        w.open("prog_info").line();
        CHIPSET.write(&mut w, "target");
        self.stage.pipe_number().write(&mut w, "type");
        self.opt_level.write(&mut w, "optLevel");
        w.atom("dbgFlags=0").atom("omitLineNum=0").line();
        self.bin.write(&mut w);
        w.line();
        w.atom(format_args!("numInputs={}", self.inputs.len()));
        w.atom(format_args!("numOutputs={}", self.outputs.len()));
        self.num_patch_constants.write(&mut w, "numPatchConstants");
        w.atom(format_args!("numSysVals={}", self.sys_vals.len()));
        self.num_barriers.write(&mut w, "numBarriers");
        for (kind, list) in [
            ("sv", &self.sys_vals),
            ("in", &self.inputs),
            ("out", &self.outputs),
        ] {
            for (i, varying) in list.iter().enumerate() {
                varying.write(&mut w, kind, i);
            }
        }
        w.line().atom("immd.bufSize=0");
        self.num_immediates.write(&mut w, "immd.count");
        w.line();
        match self.stage {
            Stage::Vertex => self.vertex.write(&mut w),
            Stage::TessCtrl | Stage::TessEval => self.tess.write(&mut w),
            Stage::Geometry => self.geometry.write(&mut w),
            Stage::Fragment => self.fragment.write(&mut w),
            Stage::Compute => self.compute.write(&mut w),
        }
        w.line();
        self.io.write(&mut w);
        w.close();
        w.out.push('\n');
        w.out
    }

    pub fn read(text: &str) -> Result<Self> {
        let list = &parse(text)?;
        if list.kind != "prog_info" {
            return Err(Error::new(format_args!(
                "expected (prog_info), found ({})",
                list.kind
            )));
        }
        let stage = usize::from(u8::read(list, "type")?);
        let stage = Stage::PIPE_ORDER
            .get(stage)
            .ok_or_else(|| Error::new("unknown stage"))?;
        let varyings = |kind: &str| {
            list.lists()
                .filter(|l| l.kind == kind)
                .map(Varying::read)
                .collect::<Result<Vec<_>>>()
        };
        let mut info = Self {
            bin: BinInfo::read(list)?,
            sys_vals: varyings("sv")?,
            inputs: varyings("in")?,
            outputs: varyings("out")?,
            num_patch_constants: Field::read(list, "numPatchConstants")?,
            num_barriers: Field::read(list, "numBarriers")?,
            num_immediates: Field::read(list, "immd.count")?,
            io: IoInfo::read(list)?,
            ..Self::new(*stage, Field::read(list, "optLevel")?)
        };
        match stage {
            Stage::Vertex => info.vertex = VertexProp::read(list)?,
            Stage::TessCtrl | Stage::TessEval => info.tess = TessProp::read(list)?,
            Stage::Geometry => info.geometry = GeometryProp::read(list)?,
            Stage::Fragment => info.fragment = FragmentProp::read(list)?,
            Stage::Compute => info.compute = ComputeProp::read(list)?,
        }
        Ok(info)
    }
}
