// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::fmt;

use crate::{
    BlockId, CacheMode, CondCode, DataType, ImgFormat, Modifier, Op, RoundMode, TexQuery,
    TexTarget, ValueId, interp,
};

/// The number of an instruction. The number of a deleted instruction is used again.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InsnId(pub u32);

impl fmt::Display for InsnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "I{}", self.0)
    }
}

impl fmt::Debug for InsnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// An operand.
#[doc(alias = "ValueRef")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Src {
    /// Set with [`Program::set_src`](crate::Program::set_src), which also changes the list of uses.
    pub(crate) value: Option<ValueId>,
    #[doc(alias = "mod")]
    pub mods: Modifier,
    /// The operands with the registers that are added to the first and second index, -1 for none.
    pub indirect: [i8; 2],
    /// The operand is such a register itself.
    #[doc(alias = "usedAsPtr")]
    pub used_as_ptr: bool,
}

impl Default for Src {
    fn default() -> Self {
        Self {
            value: None,
            mods: Modifier::NONE,
            indirect: [-1; 2],
            used_as_ptr: false,
        }
    }
}

impl Src {
    #[doc(alias = "get")]
    pub fn value(&self) -> Option<ValueId> {
        self.value
    }

    #[doc(alias = "isIndirect")]
    pub fn is_indirect(&self, dim: usize) -> bool {
        self.indirect[dim] >= 0
    }
}

/// What only some kinds of instructions have.
#[derive(Clone, Debug, PartialEq)]
pub enum Extra {
    None,
    /// The condition of a comparison.
    #[doc(alias = "setCond")]
    #[doc(alias = "CmpInstruction")]
    Cmp(CondCode),
    Tex(Box<TexInsn>),
    Flow(Flow),
}

#[doc(alias = "TexInstruction")]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TexInsn {
    pub tex: Tex,
    pub(crate) dpdx: [Src; 3],
    pub(crate) dpdy: [Src; 3],
    pub(crate) offset: [[Src; 3]; 4],
}

impl TexInsn {
    #[doc(alias = "dPdx")]
    pub fn dpdx(&self) -> &[Src; 3] {
        &self.dpdx
    }

    #[doc(alias = "dPdy")]
    pub fn dpdy(&self) -> &[Src; 3] {
        &self.dpdy
    }

    pub fn offset(&self) -> &[[Src; 3]; 4] {
        &self.offset
    }
}

/// How a texture is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tex {
    pub target: TexTarget,
    /// The numbers of the texture and of the sampler.
    pub r: u16,
    pub s: u16,
    /// The operands that are added to them, -1 for none.
    pub r_indirect_src: i8,
    pub s_indirect_src: i8,
    pub mask: u8,
    pub gather_comp: u8,
    pub live_only: bool,
    pub level_zero: bool,
    pub deriv_all: bool,
    pub bindless: bool,
    /// The number of offsets that are operands.
    pub use_offsets: i8,
    /// A constant offset.
    pub offset: [i8; 3],
    pub query: TexQuery,
    pub format: Option<ImgFormat>,
    /// The instruction is one of the short ones with a scalar result.
    pub scalar: bool,
}

impl Default for Tex {
    fn default() -> Self {
        Self {
            target: TexTarget::default(),
            r: 0,
            s: 0,
            r_indirect_src: -1,
            s_indirect_src: -1,
            mask: 0,
            gather_comp: 0,
            live_only: false,
            level_zero: false,
            deriv_all: false,
            bindless: false,
            use_offsets: 0,
            offset: [0; 3],
            query: TexQuery::default(),
            format: None,
            scalar: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowTarget {
    None,
    Block(BlockId),
    /// A function of the library for divisions and other things that the hardware does not have.
    Builtin(u32),
}

#[doc(alias = "FlowInstruction")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub target: FlowTarget,
    pub all_warp: bool,
    pub absolute: bool,
    pub limit: bool,
    pub indirect: bool,
}

impl Flow {
    #[doc(alias = "target.bb")]
    pub fn block(&self) -> Option<BlockId> {
        match self.target {
            FlowTarget::Block(block) => Some(block),
            _ => None,
        }
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self.target, FlowTarget::Builtin(_))
    }
}

#[doc(alias = "Instruction")]
#[derive(Clone, Debug)]
pub struct Insn {
    pub op: Op,
    #[doc(alias = "dType")]
    pub d_type: DataType,
    #[doc(alias = "sType")]
    pub s_type: DataType,
    /// The position in the order of the program, set by
    /// [`Program::order_instructions`](crate::Program::order_instructions).
    pub serial: i32,
    /// The condition under which the instruction runs, with [`pred_src`](Self::pred_src).
    pub cc: CondCode,
    pub rnd: RoundMode,
    pub cache: CacheMode,
    /// One of [`sub_op`](crate::sub_op).
    pub sub_op: u16,
    /// The size of the machine code in bytes.
    pub enc_size: u8,
    pub saturate: bool,
    pub join: bool,
    /// The instruction must not be removed.
    pub fixed: bool,
    pub terminator: bool,
    /// Flush denormals to zero.
    pub ftz: bool,
    /// Denormals are zero, and zero times anything is zero.
    pub dnz: bool,
    /// Bits from [`interp`].
    pub ipa: u8,
    pub lanes: u8,
    pub per_patch: bool,
    /// The program ends behind this instruction.
    pub exit: bool,
    pub mask: u8,
    pub precise: bool,
    /// Multiplies the result by a power of two.
    pub post_factor: i8,
    /// The operands with the predicate and the flags and the result with the flags, -1 for none.
    pub pred_src: i8,
    pub flags_def: i8,
    pub flags_src: i8,
    pub sched: u32,
    pub extra: Extra,
    pub(crate) defs: Vec<Option<ValueId>>,
    pub(crate) srcs: Vec<Src>,
    pub(crate) next: Option<InsnId>,
    pub(crate) prev: Option<InsnId>,
    pub(crate) bb: Option<BlockId>,
}

impl Insn {
    pub(crate) fn new(op: Op, ty: DataType) -> Self {
        Self {
            op,
            d_type: ty,
            s_type: ty,
            serial: 0,
            cc: CondCode::ALWAYS,
            rnd: RoundMode::N,
            cache: CacheMode::Ca,
            sub_op: 0,
            enc_size: 0,
            saturate: false,
            join: false,
            fixed: false,
            terminator: false,
            ftz: false,
            dnz: false,
            ipa: 0,
            lanes: 0xf,
            per_patch: false,
            exit: false,
            mask: 0,
            precise: false,
            post_factor: 0,
            pred_src: -1,
            flags_def: -1,
            flags_src: -1,
            sched: 0,
            extra: Extra::None,
            defs: Vec::new(),
            srcs: Vec::new(),
            next: None,
            prev: None,
            bb: None,
        }
    }

    pub fn next(&self) -> Option<InsnId> {
        self.next
    }

    pub fn prev(&self) -> Option<InsnId> {
        self.prev
    }

    /// The block, unless the instruction was removed from it or not inserted yet.
    pub fn bb(&self) -> Option<BlockId> {
        self.bb
    }

    /// The value of a result.
    #[doc(alias = "getDef")]
    #[doc(alias = "defExists")]
    pub fn def(&self, d: usize) -> Option<ValueId> {
        self.defs.get(d).copied().flatten()
    }

    /// The value of an operand.
    #[doc(alias = "getSrc")]
    #[doc(alias = "srcExists")]
    pub fn src(&self, s: usize) -> Option<ValueId> {
        self.srcs.get(s)?.value
    }

    /// All results, also places without a value.
    pub fn defs(&self) -> &[Option<ValueId>] {
        &self.defs
    }

    /// All operands, also places without a value. The number of them is `srcCount()`.
    pub fn srcs(&self) -> &[Src] {
        &self.srcs
    }

    /// The operand with modifier and indirect registers.
    pub fn src_ref(&self, s: usize) -> &Src {
        &self.srcs[s]
    }

    pub fn src_mut(&mut self, s: usize) -> &mut Src {
        &mut self.srcs[s]
    }

    /// The values of the results up to the first place without one.
    pub fn def_values(&self) -> impl Iterator<Item = ValueId> + '_ {
        self.defs.iter().map_while(|def| *def)
    }

    /// The values of the operands up to the first place without one.
    pub fn src_values(&self) -> impl Iterator<Item = ValueId> + '_ {
        self.srcs.iter().map_while(|src| src.value)
    }

    /// The register that is added to an index of an operand.
    #[doc(alias = "getIndirect")]
    pub fn indirect(&self, s: usize, dim: usize) -> Option<ValueId> {
        self.src(usize::try_from(self.srcs[s].indirect[dim]).ok()?)
    }

    #[doc(alias = "getPredicate")]
    pub fn predicate(&self) -> Option<ValueId> {
        self.src(usize::try_from(self.pred_src).ok()?)
    }

    #[doc(alias = "isPredicated")]
    pub fn is_predicated(&self) -> bool {
        self.pred_src >= 0
    }

    #[doc(alias = "usesFlags")]
    pub fn uses_flags(&self) -> bool {
        self.flags_src >= 0
    }

    #[doc(alias = "constrainedDefs")]
    pub fn constrained_defs(&self) -> bool {
        self.def(1).is_some() || self.op == Op::Union
    }

    #[doc(alias = "isPseudo")]
    pub fn is_pseudo(&self) -> bool {
        self.op < Op::Mov
    }

    /// Sets the types of the result and of the operands.
    #[doc(alias = "setType")]
    pub fn set_type(&mut self, d_type: DataType, s_type: DataType) {
        self.d_type = d_type;
        self.s_type = s_type;
    }

    #[doc(alias = "getInterpMode")]
    pub fn interp_mode(&self) -> u8 {
        self.ipa & interp::MODE_MASK
    }

    #[doc(alias = "getSampleMode")]
    pub fn sample_mode(&self) -> u8 {
        self.ipa & interp::SAMPLE_MASK
    }

    /// The condition if the operation is a comparison.
    #[doc(alias = "asCmp")]
    #[doc(alias = "getCondition")]
    pub fn cmp(&self) -> Option<CondCode> {
        match self.extra {
            Extra::Cmp(cc) if self.op.is_cmp() => Some(cc),
            _ => None,
        }
    }

    #[doc(alias = "setCondition")]
    pub fn set_cmp(&mut self, cc: CondCode) {
        self.extra = Extra::Cmp(cc);
    }

    /// The part for textures if the operation reads a texture or an image.
    #[doc(alias = "asTex")]
    pub fn tex(&self) -> Option<&TexInsn> {
        match &self.extra {
            Extra::Tex(tex) if self.op.is_tex_insn() => Some(tex),
            _ => None,
        }
    }

    pub fn tex_mut(&mut self) -> Option<&mut TexInsn> {
        match &mut self.extra {
            Extra::Tex(tex) if self.op.is_tex_insn() => Some(tex),
            _ => None,
        }
    }

    /// The target if the operation is a jump.
    #[doc(alias = "asFlow")]
    pub fn flow(&self) -> Option<&Flow> {
        match &self.extra {
            Extra::Flow(flow) if self.op.is_flow() => Some(flow),
            _ => None,
        }
    }

    pub fn flow_mut(&mut self) -> Option<&mut Flow> {
        match &mut self.extra {
            Extra::Flow(flow) if self.op.is_flow() => Some(flow),
            _ => None,
        }
    }

    /// The register that is added to the number of the texture.
    #[doc(alias = "getIndirectR")]
    pub fn indirect_r(&self) -> Option<ValueId> {
        self.src(usize::try_from(self.tex()?.tex.r_indirect_src).ok()?)
    }

    /// The same as [`indirect_r`](Self::indirect_r), as in the original.
    #[doc(alias = "getIndirectS")]
    pub fn indirect_s(&self) -> Option<ValueId> {
        self.indirect_r()
    }
}

impl Op {
    #[doc(alias = "isTextureOp")]
    pub fn is_texture(self) -> bool {
        (Self::Tex..=Self::Texprep).contains(&self)
    }

    #[doc(alias = "isSurfaceOp")]
    pub fn is_surface(self) -> bool {
        (Self::Suldb..=Self::Sulea).contains(&self) || self == Self::Suq
    }

    /// Whether the instruction has a [`TexInsn`].
    pub fn is_tex_insn(self) -> bool {
        self.is_texture() || self.is_surface()
    }

    /// Whether the instruction has a condition.
    pub fn is_cmp(self) -> bool {
        (Self::SetAnd..=Self::Slct).contains(&self) && self != Self::Selp
    }

    /// Whether the instruction has a [`Flow`].
    pub fn is_flow(self) -> bool {
        (Self::Bra..=Self::Join).contains(&self)
    }
}
