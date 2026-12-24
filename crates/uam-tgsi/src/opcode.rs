// SPDX-License-Identifier: MIT
// Copyright 2008 VMware, Inc.
// Copyright 2009-2010 VMware, Inc.

use crate::info::{Info, OutputMode};

macro_rules! opcodes {
    ($($variant:ident = $number:literal, $name:literal, $dst:literal, $src:literal, $mode:ident $(, $flag:ident)*;)*) => {
        #[doc(alias = "tgsi_opcode")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Opcode { $($variant = $number),* }

        impl Opcode {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            pub fn from_number(number: u32) -> Option<Self> {
                match number { $($number => Some(Self::$variant),)* _ => None }
            }

            #[doc(alias = "tgsi_get_opcode_name")]
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),* }
            }

            #[doc(alias = "tgsi_get_opcode_info")]
            pub fn info(self) -> Info {
                match self {
                    $(Self::$variant => Info {
                        $($flag: true,)*
                        ..Info::new($dst, $src, OutputMode::$mode)
                    }),*
                }
            }
        }
    };
}

opcodes! {
    Arl = 0, "ARL", 1, 1, Componentwise;
    Mov = 1, "MOV", 1, 1, Componentwise;
    Lit = 2, "LIT", 1, 1, ChanDependent;
    Rcp = 3, "RCP", 1, 1, Replicate;
    Rsq = 4, "RSQ", 1, 1, Replicate;
    Exp = 5, "EXP", 1, 1, ChanDependent;
    Log = 6, "LOG", 1, 1, ChanDependent;
    Mul = 7, "MUL", 1, 2, Componentwise;
    Add = 8, "ADD", 1, 2, Componentwise;
    Dp3 = 9, "DP3", 1, 2, Replicate;
    Dp4 = 10, "DP4", 1, 2, Replicate;
    Dst = 11, "DST", 1, 2, ChanDependent;
    Min = 12, "MIN", 1, 2, Componentwise;
    Max = 13, "MAX", 1, 2, Componentwise;
    Slt = 14, "SLT", 1, 2, Componentwise;
    Sge = 15, "SGE", 1, 2, Componentwise;
    Mad = 16, "MAD", 1, 3, Componentwise;
    TexLz = 17, "TEX_LZ", 1, 2, Other, is_tex;
    Lrp = 18, "LRP", 1, 3, Componentwise;
    Fma = 19, "FMA", 1, 3, Componentwise;
    Sqrt = 20, "SQRT", 1, 1, Replicate;
    Ldexp = 21, "LDEXP", 1, 2, Componentwise;
    F2u64 = 22, "F2U64", 1, 1, Componentwise;
    F2i64 = 23, "F2I64", 1, 1, Componentwise;
    Frc = 24, "FRC", 1, 1, Componentwise;
    TxfLz = 25, "TXF_LZ", 1, 2, Other, is_tex;
    Flr = 26, "FLR", 1, 1, Componentwise;
    Round = 27, "ROUND", 1, 1, Componentwise;
    Ex2 = 28, "EX2", 1, 1, Replicate;
    Lg2 = 29, "LG2", 1, 1, Replicate;
    Pow = 30, "POW", 1, 2, Replicate;
    U2i64 = 32, "U2I64", 1, 1, Componentwise;
    Clock = 33, "CLOCK", 1, 0, Other;
    I2i64 = 34, "I2I64", 1, 1, Componentwise;
    Cos = 36, "COS", 1, 1, Replicate;
    Ddx = 37, "DDX", 1, 1, Componentwise;
    Ddy = 38, "DDY", 1, 1, Componentwise;
    Kill = 39, "KILL", 0, 0, None;
    Pk2h = 40, "PK2H", 1, 1, Replicate;
    Pk2us = 41, "PK2US", 1, 1, Replicate;
    Pk4b = 42, "PK4B", 1, 1, Replicate;
    Pk4ub = 43, "PK4UB", 1, 1, Replicate;
    D2u64 = 44, "D2U64", 1, 1, Componentwise;
    Seq = 45, "SEQ", 1, 2, Componentwise;
    D2i64 = 46, "D2I64", 1, 1, Componentwise;
    Sgt = 47, "SGT", 1, 2, Componentwise;
    Sin = 48, "SIN", 1, 1, Replicate;
    Sle = 49, "SLE", 1, 2, Componentwise;
    Sne = 50, "SNE", 1, 2, Componentwise;
    U642d = 51, "U642D", 1, 1, Componentwise;
    Tex = 52, "TEX", 1, 2, Other, is_tex;
    Txd = 53, "TXD", 1, 4, Other, is_tex;
    Txp = 54, "TXP", 1, 2, Other, is_tex;
    Up2h = 55, "UP2H", 1, 1, ChanDependent;
    Up2us = 56, "UP2US", 1, 1, ChanDependent;
    Up4b = 57, "UP4B", 1, 1, ChanDependent;
    Up4ub = 58, "UP4UB", 1, 1, ChanDependent;
    U642f = 59, "U642F", 1, 1, Componentwise;
    I642f = 60, "I642F", 1, 1, Componentwise;
    Arr = 61, "ARR", 1, 1, Componentwise;
    I642d = 62, "I642D", 1, 1, Componentwise;
    Cal = 63, "CAL", 0, 0, None, is_branch;
    Ret = 64, "RET", 0, 0, None;
    Ssg = 65, "SSG", 1, 1, Componentwise;
    Cmp = 66, "CMP", 1, 3, Componentwise;
    Txb = 68, "TXB", 1, 2, Other, is_tex;
    Fbfetch = 69, "FBFETCH", 1, 1, Other;
    Div = 70, "DIV", 1, 2, Componentwise;
    Dp2 = 71, "DP2", 1, 2, Replicate;
    Txl = 72, "TXL", 1, 2, Other, is_tex;
    Brk = 73, "BRK", 0, 0, None;
    If = 74, "IF", 0, 1, None, is_branch, post_indent;
    Uif = 75, "UIF", 0, 1, None, is_branch, post_indent;
    ReadInvoc = 76, "READ_INVOC", 1, 2, Componentwise;
    Else = 77, "ELSE", 0, 0, None, is_branch, pre_dedent, post_indent;
    Endif = 78, "ENDIF", 0, 0, None, pre_dedent;
    DdxFine = 79, "DDX_FINE", 1, 1, Componentwise;
    DdyFine = 80, "DDY_FINE", 1, 1, Componentwise;
    Ceil = 83, "CEIL", 1, 1, Componentwise;
    I2f = 84, "I2F", 1, 1, Componentwise;
    Not = 85, "NOT", 1, 1, Componentwise;
    Trunc = 86, "TRUNC", 1, 1, Componentwise;
    Shl = 87, "SHL", 1, 2, Componentwise;
    Ballot = 88, "BALLOT", 1, 1, Other;
    And = 89, "AND", 1, 2, Componentwise;
    Or = 90, "OR", 1, 2, Componentwise;
    Mod = 91, "MOD", 1, 2, Componentwise;
    Xor = 92, "XOR", 1, 2, Componentwise;
    Txf = 94, "TXF", 1, 2, Other, is_tex;
    Txq = 95, "TXQ", 1, 2, Other, is_tex;
    Cont = 96, "CONT", 0, 0, None;
    Emit = 97, "EMIT", 0, 1, None;
    Endprim = 98, "ENDPRIM", 0, 1, None;
    Bgnloop = 99, "BGNLOOP", 0, 0, None, is_branch, post_indent;
    Bgnsub = 100, "BGNSUB", 0, 0, None, post_indent;
    Endloop = 101, "ENDLOOP", 0, 0, None, is_branch, pre_dedent;
    Endsub = 102, "ENDSUB", 0, 0, None, pre_dedent;
    Atomfadd = 103, "ATOMFADD", 1, 3, Other, is_store;
    Txqs = 104, "TXQS", 1, 1, Other, is_tex;
    Resq = 105, "RESQ", 1, 1, Other;
    ReadFirst = 106, "READ_FIRST", 1, 1, Componentwise;
    Nop = 107, "NOP", 0, 0, None;
    Fseq = 108, "FSEQ", 1, 2, Componentwise;
    Fsge = 109, "FSGE", 1, 2, Componentwise;
    Fslt = 110, "FSLT", 1, 2, Componentwise;
    Fsne = 111, "FSNE", 1, 2, Componentwise;
    Membar = 112, "MEMBAR", 0, 1, Other;
    KillIf = 116, "KILL_IF", 0, 1, None;
    End = 117, "END", 0, 0, None;
    Dfma = 118, "DFMA", 1, 3, Componentwise;
    F2i = 119, "F2I", 1, 1, Componentwise;
    Idiv = 120, "IDIV", 1, 2, Componentwise;
    Imax = 121, "IMAX", 1, 2, Componentwise;
    Imin = 122, "IMIN", 1, 2, Componentwise;
    Ineg = 123, "INEG", 1, 1, Componentwise;
    Isge = 124, "ISGE", 1, 2, Componentwise;
    Ishr = 125, "ISHR", 1, 2, Componentwise;
    Islt = 126, "ISLT", 1, 2, Componentwise;
    F2u = 127, "F2U", 1, 1, Componentwise;
    U2f = 128, "U2F", 1, 1, Componentwise;
    Uadd = 129, "UADD", 1, 2, Componentwise;
    Udiv = 130, "UDIV", 1, 2, Componentwise;
    Umad = 131, "UMAD", 1, 3, Componentwise;
    Umax = 132, "UMAX", 1, 2, Componentwise;
    Umin = 133, "UMIN", 1, 2, Componentwise;
    Umod = 134, "UMOD", 1, 2, Componentwise;
    Umul = 135, "UMUL", 1, 2, Componentwise;
    Useq = 136, "USEQ", 1, 2, Componentwise;
    Usge = 137, "USGE", 1, 2, Componentwise;
    Ushr = 138, "USHR", 1, 2, Componentwise;
    Uslt = 139, "USLT", 1, 2, Componentwise;
    Usne = 140, "USNE", 1, 2, Componentwise;
    Switch = 141, "SWITCH", 0, 1, None;
    Case = 142, "CASE", 0, 1, None;
    Default = 143, "DEFAULT", 0, 0, None;
    Endswitch = 144, "ENDSWITCH", 0, 0, None;
    Sample = 145, "SAMPLE", 1, 3, Other;
    SampleI = 146, "SAMPLE_I", 1, 2, Other;
    SampleIMs = 147, "SAMPLE_I_MS", 1, 3, Other;
    SampleB = 148, "SAMPLE_B", 1, 4, Other;
    SampleC = 149, "SAMPLE_C", 1, 4, Other;
    SampleCLz = 150, "SAMPLE_C_LZ", 1, 4, Other;
    SampleD = 151, "SAMPLE_D", 1, 5, Other;
    SampleL = 152, "SAMPLE_L", 1, 4, Other;
    Gather4 = 153, "GATHER4", 1, 3, Other;
    Sviewinfo = 154, "SVIEWINFO", 1, 2, Other;
    SamplePos = 155, "SAMPLE_POS", 1, 2, Other;
    SampleInfo = 156, "SAMPLE_INFO", 1, 2, Other;
    Uarl = 157, "UARL", 1, 1, Componentwise;
    Ucmp = 158, "UCMP", 1, 3, Componentwise;
    Iabs = 159, "IABS", 1, 1, Componentwise;
    Issg = 160, "ISSG", 1, 1, Componentwise;
    Load = 161, "LOAD", 1, 2, Other;
    Store = 162, "STORE", 1, 2, Other, is_store;
    Img2hnd = 163, "IMG2HND", 1, 1, Other;
    Samp2hnd = 164, "SAMP2HND", 1, 1, Other, is_tex;
    Barrier = 166, "BARRIER", 0, 0, Other;
    Atomuadd = 167, "ATOMUADD", 1, 3, Other, is_store;
    Atomxchg = 168, "ATOMXCHG", 1, 3, Other, is_store;
    Atomcas = 169, "ATOMCAS", 1, 4, Other, is_store;
    Atomand = 170, "ATOMAND", 1, 3, Other, is_store;
    Atomor = 171, "ATOMOR", 1, 3, Other, is_store;
    Atomxor = 172, "ATOMXOR", 1, 3, Other, is_store;
    Atomumin = 173, "ATOMUMIN", 1, 3, Other, is_store;
    Atomumax = 174, "ATOMUMAX", 1, 3, Other, is_store;
    Atomimin = 175, "ATOMIMIN", 1, 3, Other, is_store;
    Atomimax = 176, "ATOMIMAX", 1, 3, Other, is_store;
    Tex2 = 177, "TEX2", 1, 3, Other, is_tex;
    Txb2 = 178, "TXB2", 1, 3, Other, is_tex;
    Txl2 = 179, "TXL2", 1, 3, Other, is_tex;
    ImulHi = 180, "IMUL_HI", 1, 2, Componentwise;
    UmulHi = 181, "UMUL_HI", 1, 2, Componentwise;
    Tg4 = 182, "TG4", 1, 3, Other, is_tex;
    Lodq = 183, "LODQ", 1, 2, Other, is_tex;
    Ibfe = 184, "IBFE", 1, 3, Componentwise;
    Ubfe = 185, "UBFE", 1, 3, Componentwise;
    Bfi = 186, "BFI", 1, 4, Componentwise;
    Brev = 187, "BREV", 1, 1, Componentwise;
    Popc = 188, "POPC", 1, 1, Componentwise;
    Lsb = 189, "LSB", 1, 1, Componentwise;
    Imsb = 190, "IMSB", 1, 1, Componentwise;
    Umsb = 191, "UMSB", 1, 1, Componentwise;
    InterpCentroid = 192, "INTERP_CENTROID", 1, 1, Other;
    InterpSample = 193, "INTERP_SAMPLE", 1, 2, Other;
    InterpOffset = 194, "INTERP_OFFSET", 1, 2, Other;
    F2d = 195, "F2D", 1, 1, Componentwise;
    D2f = 196, "D2F", 1, 1, Componentwise;
    Dabs = 197, "DABS", 1, 1, Componentwise;
    Dneg = 198, "DNEG", 1, 1, Componentwise;
    Dadd = 199, "DADD", 1, 2, Componentwise;
    Dmul = 200, "DMUL", 1, 2, Componentwise;
    Dmax = 201, "DMAX", 1, 2, Componentwise;
    Dmin = 202, "DMIN", 1, 2, Componentwise;
    Dslt = 203, "DSLT", 1, 2, Componentwise;
    Dsge = 204, "DSGE", 1, 2, Componentwise;
    Dseq = 205, "DSEQ", 1, 2, Componentwise;
    Dsne = 206, "DSNE", 1, 2, Componentwise;
    Drcp = 207, "DRCP", 1, 1, Componentwise;
    Dsqrt = 208, "DSQRT", 1, 1, Componentwise;
    Dmad = 209, "DMAD", 1, 3, Componentwise;
    Dfrac = 210, "DFRAC", 1, 1, Componentwise;
    Dldexp = 211, "DLDEXP", 1, 2, Componentwise;
    Dfracexp = 212, "DFRACEXP", 2, 1, Replicate;
    D2i = 213, "D2I", 1, 1, Componentwise;
    I2d = 214, "I2D", 1, 1, Componentwise;
    D2u = 215, "D2U", 1, 1, Componentwise;
    U2d = 216, "U2D", 1, 1, Componentwise;
    Drsq = 217, "DRSQ", 1, 1, Componentwise;
    Dtrunc = 218, "DTRUNC", 1, 1, Componentwise;
    Dceil = 219, "DCEIL", 1, 1, Componentwise;
    Dflr = 220, "DFLR", 1, 1, Componentwise;
    Dround = 221, "DROUND", 1, 1, Componentwise;
    Dssg = 222, "DSSG", 1, 1, Componentwise;
    VoteAny = 223, "VOTE_ANY", 1, 1, Componentwise;
    VoteAll = 224, "VOTE_ALL", 1, 1, Componentwise;
    VoteEq = 225, "VOTE_EQ", 1, 1, Componentwise;
    U64seq = 226, "U64SEQ", 1, 2, Componentwise;
    U64sne = 227, "U64SNE", 1, 2, Componentwise;
    I64slt = 228, "I64SLT", 1, 2, Componentwise;
    U64slt = 229, "U64SLT", 1, 2, Componentwise;
    I64sge = 230, "I64SGE", 1, 2, Componentwise;
    U64sge = 231, "U64SGE", 1, 2, Componentwise;
    I64min = 232, "I64MIN", 1, 2, Componentwise;
    U64min = 233, "U64MIN", 1, 2, Componentwise;
    I64max = 234, "I64MAX", 1, 2, Componentwise;
    U64max = 235, "U64MAX", 1, 2, Componentwise;
    I64abs = 236, "I64ABS", 1, 1, Componentwise;
    I64ssg = 237, "I64SSG", 1, 1, Componentwise;
    I64neg = 238, "I64NEG", 1, 1, Componentwise;
    U64add = 239, "U64ADD", 1, 2, Componentwise;
    U64mul = 240, "U64MUL", 1, 2, Componentwise;
    U64shl = 241, "U64SHL", 1, 2, Componentwise;
    I64shr = 242, "I64SHR", 1, 2, Componentwise;
    U64shr = 243, "U64SHR", 1, 2, Componentwise;
    I64div = 244, "I64DIV", 1, 2, Componentwise;
    U64div = 245, "U64DIV", 1, 2, Componentwise;
    I64mod = 246, "I64MOD", 1, 2, Componentwise;
    U64mod = 247, "U64MOD", 1, 2, Componentwise;
    Ddiv = 248, "DDIV", 1, 2, Componentwise;
    Lod = 249, "LOD", 1, 3, Other;
}
