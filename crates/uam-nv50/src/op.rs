// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use uam_types::named_enum;

macro_rules! ops {
    ($($variant:ident = $name:literal, $num_src:literal, $class:ident;)*) => {
        named_enum! {
            #[doc(alias = "operation")]
            pub enum Op { $($variant = $name),* }
        }

        impl Op {
            /// The number of operands without predicate, flags and indirect registers.
            #[doc(alias = "getOpSrcNr")]
            pub fn num_src(self) -> u8 {
                match self { $(Self::$variant => $num_src),* }
            }

            #[doc(alias = "getOpClass")]
            pub fn class(self) -> OpClass {
                match self { $(Self::$variant => OpClass::$class),* }
            }
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpClass {
    Move,
    Load,
    Store,
    Arith,
    Shift,
    Sfu,
    Logic,
    Compare,
    Convert,
    Atomic,
    Texture,
    Surface,
    Flow,
    Pseudo,
    Vector,
    Bitfield,
    Control,
    Other,
}

ops! {
    Nop = "nop", 0, Other;
    Phi = "phi", 0, Pseudo;
    Union = "union", 0, Pseudo;
    Split = "split", 0, Pseudo;
    Merge = "merge", 0, Pseudo;
    Constraint = "consec", 0, Pseudo;
    Mov = "mov", 1, Move;
    Load = "ld", 1, Load;
    Store = "st", 2, Store;
    Add = "add", 2, Arith;
    Sub = "sub", 2, Arith;
    Mul = "mul", 2, Arith;
    Div = "div", 2, Arith;
    Mod = "mod", 2, Arith;
    Mad = "mad", 3, Arith;
    Fma = "fma", 3, Arith;
    Sad = "sad", 3, Arith;
    Shladd = "shladd", 3, Arith;
    Xmad = "xmad", 3, Arith;
    Abs = "abs", 1, Convert;
    Neg = "neg", 1, Convert;
    Not = "not", 1, Logic;
    And = "and", 2, Logic;
    Or = "or", 2, Logic;
    Xor = "xor", 2, Logic;
    Shl = "shl", 2, Shift;
    Shr = "shr", 2, Shift;
    Max = "max", 2, Compare;
    Min = "min", 2, Compare;
    Sat = "sat", 1, Convert;
    Ceil = "ceil", 1, Convert;
    Floor = "floor", 1, Convert;
    Trunc = "trunc", 1, Convert;
    Cvt = "cvt", 1, Convert;
    SetAnd = "set and", 3, Compare;
    SetOr = "set or", 3, Compare;
    SetXor = "set xor", 3, Compare;
    Set = "set", 2, Compare;
    Selp = "selp", 3, Compare;
    Slct = "slct", 3, Compare;
    Rcp = "rcp", 1, Sfu;
    Rsq = "rsq", 1, Sfu;
    Lg2 = "lg2", 1, Sfu;
    Sin = "sin", 1, Sfu;
    Cos = "cos", 1, Sfu;
    Ex2 = "ex2", 1, Sfu;
    Exp = "exp", 1, Sfu;
    Log = "log", 1, Sfu;
    Presin = "presin", 1, Sfu;
    Preex2 = "preex2", 1, Sfu;
    Sqrt = "sqrt", 1, Sfu;
    Pow = "pow", 2, Sfu;
    Bra = "bra", 0, Flow;
    Call = "call", 0, Flow;
    Ret = "ret", 0, Flow;
    Cont = "cont", 0, Flow;
    Break = "break", 0, Flow;
    Preret = "preret", 0, Flow;
    Precont = "precont", 0, Flow;
    Prebreak = "prebreak", 0, Flow;
    Brkpt = "brkpt", 0, Flow;
    Joinat = "joinat", 0, Flow;
    Join = "join", 0, Flow;
    Discard = "discard", 0, Flow;
    Exit = "exit", 0, Flow;
    Membar = "membar", 0, Control;
    Vfetch = "vfetch", 1, Load;
    Pfetch = "pfetch", 1, Other;
    Afetch = "afetch", 1, Other;
    Export = "export", 2, Store;
    Linterp = "linterp", 1, Sfu;
    Pinterp = "pinterp", 2, Sfu;
    Emit = "emit", 1, Control;
    Restart = "restart", 1, Control;
    Tex = "tex", 1, Texture;
    Txb = "texbias", 1, Texture;
    Txl = "texlod", 1, Texture;
    Txf = "texfetch", 1, Texture;
    Txq = "texquery", 1, Texture;
    Txd = "texgrad", 1, Texture;
    Txg = "texgather", 1, Texture;
    Txlq = "texquerylod", 1, Texture;
    Texcsaa = "texcsaa", 1, Texture;
    Texprep = "texprep", 2, Texture;
    Suldb = "suldb", 1, Surface;
    Suldp = "suldp", 1, Surface;
    Sustb = "sustb", 2, Atomic;
    Sustp = "sustp", 2, Surface;
    Suredb = "suredb", 2, Surface;
    Suredp = "suredp", 2, Surface;
    Sulea = "sulea", 2, Surface;
    Subfm = "subfm", 3, Other;
    Suclamp = "suclamp", 3, Other;
    Sueau = "sueau", 3, Other;
    Suq = "suq", 1, Other;
    Madsp = "madsp", 3, Arith;
    Texbar = "texbar", 0, Other;
    Dfdx = "dfdx", 1, Other;
    Dfdy = "dfdy", 1, Other;
    Rdsv = "rdsv", 1, Other;
    Wrsv = "wrsv", 2, Other;
    Pixld = "pixld", 1, Other;
    Quadop = "quadop", 2, Other;
    Quadon = "quadon", 0, Control;
    Quadpop = "quadpop", 0, Control;
    Popcnt = "popcnt", 2, Bitfield;
    Insbf = "insbf", 3, Bitfield;
    Extbf = "extbf", 2, Bitfield;
    Bfind = "bfind", 1, Bitfield;
    Permt = "permt", 3, Bitfield;
    Atom = "atom", 2, Atomic;
    Bar = "bar", 2, Control;
    Vadd = "vadd", 2, Vector;
    Vavg = "vavg", 2, Vector;
    Vmin = "vmin", 2, Vector;
    Vmax = "vmax", 2, Vector;
    Vsad = "vsad", 3, Vector;
    Vset = "vset", 2, Vector;
    Vshr = "vshr", 2, Vector;
    Vshl = "vshl", 2, Vector;
    Vsel = "vsel", 2, Vector;
    Cctl = "cctl", 1, Control;
    Shfl = "shfl", 3, Other;
    Vote = "vote", 1, Other;
    Bufq = "bufq", 1, Other;
}
