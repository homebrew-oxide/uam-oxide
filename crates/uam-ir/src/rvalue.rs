// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_types::{BaseType, Type, named_enum};

use crate::{Constant, Ir, Op, VarId};

/// A variable that is read or written, with the type that it had when this was made.
#[doc(alias = "ir_dereference_variable")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deref {
    pub ty: Type,
    pub var: VarId,
}

/// Something with a value.
#[doc(alias = "ir_rvalue")]
#[derive(Clone, Debug)]
pub enum Rvalue {
    /// The value of something that has an error.
    #[doc(alias = "error_value")]
    Error,
    Constant(Box<Constant>),
    Var(Deref),
    Index(Index),
    Field(Field),
    Expr(Expr),
    Swizzle(Swizzle),
    Texture(Box<Texture>),
}

/// An element of an array, a column of a matrix or a component of a vector.
#[doc(alias = "ir_dereference_array")]
#[derive(Clone, Debug)]
pub struct Index {
    pub ty: Type,
    pub array: Box<Rvalue>,
    pub index: Box<Rvalue>,
}

#[doc(alias = "ir_dereference_record")]
#[derive(Clone, Debug)]
pub struct Field {
    pub ty: Type,
    pub record: Box<Rvalue>,
    pub field: usize,
}

#[doc(alias = "ir_expression")]
#[derive(Clone, Debug)]
pub struct Expr {
    pub op: Op,
    pub ty: Type,
    pub operands: Vec<Rvalue>,
}

/// Which components a swizzle takes.
#[doc(alias = "ir_swizzle_mask")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask {
    /// The ones behind `count` are 0 or what the maker of the mask left there.
    pub components: [u8; 4],
    pub count: u8,
}

impl Mask {
    pub fn new(components: [u8; 4], count: u32) -> Self {
        let mut mask = Self {
            components,
            count: count as u8,
        };
        mask.components[count as usize..].fill(0);
        mask
    }

    /// The components that are taken.
    pub fn used(&self) -> &[u8] {
        &self.components[..usize::from(self.count)]
    }

    pub fn has_duplicates(&self) -> bool {
        let used = self.used();
        (1..used.len()).any(|i| used[..i].contains(&used[i]))
    }
}

#[doc(alias = "ir_swizzle")]
#[derive(Clone, Debug)]
pub struct Swizzle {
    pub ty: Type,
    pub mask: Mask,
    pub value: Box<Rvalue>,
}

named_enum! {
    #[doc(alias = "ir_texture_opcode")]
    pub enum TextureOp {
        Tex = "tex",
        /// With a bias.
        Txb = "txb",
        /// With an explicit level.
        Txl = "txl",
        /// With explicit derivatives.
        Txd = "txd",
        /// Fetches one texel.
        Txf = "txf",
        TxfMs = "txf_ms",
        /// The size of the texture.
        Txs = "txs",
        Lod = "lod",
        /// Gathers one component of four texels.
        Tg4 = "tg4",
        QueryLevels = "query_levels",
        TextureSamples = "texture_samples",
        SamplesIdentical = "samples_identical",
    }
}

/// The operand that only some texture operations have.
#[derive(Clone, Debug)]
pub enum LodInfo {
    None,
    /// The level, bias, number of the sample or component.
    Lod(Rvalue),
    Grad(Rvalue, Rvalue),
}

#[doc(alias = "ir_texture")]
#[derive(Clone, Debug)]
pub struct Texture {
    pub op: TextureOp,
    pub ty: Type,
    pub sampler: Rvalue,
    pub coordinate: Option<Rvalue>,
    pub projector: Option<Rvalue>,
    pub shadow_comparator: Option<Rvalue>,
    pub offset: Option<Rvalue>,
    pub lod_info: LodInfo,
}

impl Rvalue {
    pub fn ty(&self) -> Type {
        match self {
            Self::Error => Type::ERROR,
            Self::Constant(c) => c.ty,
            Self::Var(d) => d.ty,
            Self::Index(i) => i.ty,
            Self::Field(f) => f.ty,
            Self::Expr(e) => e.ty,
            Self::Swizzle(s) => s.ty,
            Self::Texture(t) => t.ty,
        }
    }

    /// An element of `array`, which can also be a matrix or a vector.
    pub fn index(array: impl Into<Self>, index: impl Into<Self>) -> Self {
        let array = array.into();
        let ty = array.ty();
        let ty = if let Some(element) = ty.element() {
            element
        } else if ty.is_matrix() {
            ty.column_type()
        } else if ty.is_vector() {
            ty.base_type()
        } else {
            Type::ERROR
        };
        Self::Index(Index {
            ty,
            array: Box::new(array),
            index: Box::new(index.into()),
        })
    }

    /// A member of a structure or of an interface block. The type is [`Type::ERROR`] if there is
    /// no member with this name.
    pub fn field(record: impl Into<Self>, name: &str) -> Self {
        let record = record.into();
        let ty = record.ty();
        Self::Field(Field {
            ty: ty.field_type(name),
            field: ty.field_index(name).unwrap_or(usize::MAX),
            record: Box::new(record),
        })
    }

    pub fn swizzle(value: impl Into<Self>, components: [u8; 4], count: u32) -> Self {
        Self::masked(value, Mask::new(components, count))
    }

    pub fn masked(value: impl Into<Self>, mask: Mask) -> Self {
        let value = value.into();
        Self::Swizzle(Swizzle {
            ty: Type::instance(value.ty().base, mask.count.into(), 1, 0, false),
            mask,
            value: Box::new(value),
        })
    }

    /// The swizzle that a text such as `xyz` or `rg` stands for, `None` if the text is not one.
    #[doc(alias = "ir_swizzle::create")]
    pub fn named_swizzle(value: Self, text: &str, vector_length: u32) -> Option<Self> {
        let sets = ["xyzw", "rgba", "stpq"];
        let set = sets
            .into_iter()
            .find(|s| text.chars().next().is_some_and(|c| s.contains(c)))?;
        if text.len() > 4 {
            return None;
        }
        let mut components = [0; 4];
        for (component, c) in components.iter_mut().zip(text.chars()) {
            let index = set.find(c).filter(|&i| i < vector_length as usize)?;
            *component = index as u8;
        }
        Some(Self::swizzle(value, components, text.len() as u32))
    }

    pub fn expr(op: Op, ty: Type, operands: Vec<Self>) -> Self {
        Self::Expr(Expr { op, ty, operands })
    }

    pub fn as_constant(&self) -> Option<&Constant> {
        match self {
            Self::Constant(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_expr(&self) -> Option<&Expr> {
        match self {
            Self::Expr(e) => Some(e),
            _ => None,
        }
    }

    pub fn as_var(&self) -> Option<VarId> {
        match self {
            Self::Var(d) => Some(d.var),
            _ => None,
        }
    }

    /// Whether this is a variable or a part of something.
    #[doc(alias = "as_dereference")]
    pub fn is_dereference(&self) -> bool {
        matches!(self, Self::Var(_) | Self::Index(_) | Self::Field(_))
    }

    /// The variable that this is, or is a part of.
    pub fn variable_referenced(&self) -> Option<VarId> {
        match self {
            Self::Var(d) => Some(d.var),
            Self::Index(i) => i.array.variable_referenced(),
            Self::Field(f) => f.record.variable_referenced(),
            Self::Swizzle(s) => s.value.variable_referenced(),
            Self::Expr(e) if matches!(e.op, Op::VectorExtract | Op::VectorInsert) => {
                e.operands[0].variable_referenced()
            }
            _ => None,
        }
    }

    #[doc(alias = "whole_variable_referenced")]
    pub fn whole_variable(&self) -> Option<VarId> {
        self.as_var()
    }

    /// Whether it can be written to. `has_bindless` is true behind the front end.
    pub fn is_lvalue(&self, ir: &Ir, has_bindless: bool) -> bool {
        if let Self::Swizzle(s) = self {
            return !s.mask.has_duplicates() && s.value.is_lvalue(ir, has_bindless);
        }
        if !self.is_dereference() {
            return false;
        }
        let Some(var) = self.variable_referenced() else {
            return false;
        };
        if ir[var].data.read_only {
            return false;
        }
        let ty = self.ty();
        has_bindless && (ty.contains_sampler() || ty.contains_image()) || !ty.contains_opaque()
    }

    pub fn is_zero(&self) -> bool {
        self.as_constant().is_some_and(Constant::is_zero)
    }

    pub fn is_one(&self) -> bool {
        self.as_constant().is_some_and(Constant::is_one)
    }

    pub fn is_negative_one(&self) -> bool {
        self.as_constant().is_some_and(Constant::is_negative_one)
    }

    /// The values that this one is made of, in the order in which the original visits them.
    pub fn operands(&self) -> Vec<&Self> {
        match self {
            Self::Error | Self::Constant(_) | Self::Var(_) => Vec::new(),
            Self::Index(i) => vec![&i.index, &i.array],
            Self::Field(f) => vec![&f.record],
            Self::Expr(e) => e.operands.iter().collect(),
            Self::Swizzle(s) => vec![&s.value],
            Self::Texture(t) => {
                let Texture {
                    sampler,
                    coordinate,
                    projector,
                    shadow_comparator,
                    offset,
                    lod_info,
                    ..
                } = &**t;
                let mut all = vec![sampler];
                all.extend(
                    [coordinate, projector, shadow_comparator, offset]
                        .into_iter()
                        .flatten(),
                );
                match lod_info {
                    LodInfo::None => {}
                    LodInfo::Lod(lod) => all.push(lod),
                    LodInfo::Grad(x, y) => all.extend([x, y]),
                }
                all
            }
        }
    }

    /// The memory for this value, see [`crate::Ir::is_too_large`].
    pub(crate) fn size(&self) -> usize {
        match self {
            Self::Error | Self::Var(_) => 1,
            Self::Constant(constant) => constant.size(),
            _ => 1 + self.operands().into_iter().map(Self::size).sum::<usize>(),
        }
    }

    /// Like [`Rvalue::operands`], to change them.
    pub fn operands_mut(&mut self) -> Vec<&mut Self> {
        match self {
            Self::Error | Self::Constant(_) | Self::Var(_) => Vec::new(),
            Self::Index(i) => vec![&mut i.index, &mut i.array],
            Self::Field(f) => vec![&mut f.record],
            Self::Expr(e) => e.operands.iter_mut().collect(),
            Self::Swizzle(s) => vec![&mut s.value],
            Self::Texture(t) => {
                let Texture {
                    sampler,
                    coordinate,
                    projector,
                    shadow_comparator,
                    offset,
                    lod_info,
                    ..
                } = &mut **t;
                let mut all = vec![sampler];
                all.extend(
                    [coordinate, projector, shadow_comparator, offset]
                        .into_iter()
                        .flatten(),
                );
                match lod_info {
                    LodInfo::None => {}
                    LodInfo::Lod(lod) => all.push(lod),
                    LodInfo::Grad(x, y) => all.extend([x, y]),
                }
                all
            }
        }
    }

    /// Whether both are the same tree. `ignore_swizzles` leaves the masks of swizzles out.
    pub fn equals(&self, other: &Self, ignore_swizzles: bool) -> bool {
        if let (Self::Var(a), Self::Var(b)) = (self, other) {
            return a.var == b.var;
        }
        if self.ty() != other.ty() {
            return false;
        }
        match (self, other) {
            // Looks only at as many 32-bit words as there are components, and at nothing of an
            // array, like the original.
            (Self::Constant(a), Self::Constant(b)) => {
                (0..a.ty.components() as usize).all(|i| match a.ty.base {
                    BaseType::Double => a.f64(i) == b.f64(i),
                    _ => a.word(i) == b.word(i),
                })
            }
            (Self::Index(a), Self::Index(b)) => {
                a.array.equals(&b.array, ignore_swizzles)
                    && a.index.equals(&b.index, ignore_swizzles)
            }
            (Self::Swizzle(a), Self::Swizzle(b)) => {
                (ignore_swizzles || a.mask.components == b.mask.components)
                    && a.value.equals(&b.value, ignore_swizzles)
            }
            (Self::Expr(a), Self::Expr(b)) => {
                a.op == b.op
                    && a.operands
                        .iter()
                        .zip(&b.operands)
                        .all(|(a, b)| a.equals(b, ignore_swizzles))
            }
            (Self::Texture(a), Self::Texture(b)) => {
                let same = |a: &Option<Self>, b: &Option<Self>| match (a, b) {
                    (Some(a), Some(b)) => a.equals(b, ignore_swizzles),
                    (None, None) => true,
                    _ => false,
                };
                a.op == b.op
                    && same(&a.coordinate, &b.coordinate)
                    && same(&a.projector, &b.projector)
                    && same(&a.shadow_comparator, &b.shadow_comparator)
                    && same(&a.offset, &b.offset)
                    && a.sampler.equals(&b.sampler, ignore_swizzles)
                    && match (&a.lod_info, &b.lod_info) {
                        (LodInfo::Lod(a), LodInfo::Lod(b)) => a.equals(b, ignore_swizzles),
                        (LodInfo::Grad(ax, ay), LodInfo::Grad(bx, by)) => {
                            ax.equals(bx, ignore_swizzles) && ay.equals(by, ignore_swizzles)
                        }
                        (LodInfo::None, LodInfo::None) => true,
                        _ => false,
                    }
            }
            // The original does not compare members of structures.
            _ => false,
        }
    }

    /// The value inside of `min(max(x, 0), 1)`.
    #[doc(alias = "as_rvalue_to_saturate")]
    pub fn to_saturate(&self) -> Option<&Self> {
        fn other(value: &Rvalue, op: Op, is: fn(&Rvalue) -> bool) -> Option<&Rvalue> {
            let e = value.as_expr().filter(|e| e.op == op)?;
            if is(&e.operands[0]) {
                Some(&e.operands[1])
            } else if is(&e.operands[1]) {
                Some(&e.operands[0])
            } else {
                None
            }
        }
        if let Some(inner) = other(self, Op::Max, Self::is_zero) {
            other(inner, Op::Min, Self::is_one)
        } else {
            other(other(self, Op::Min, Self::is_one)?, Op::Max, Self::is_zero)
        }
    }
}

impl From<Deref> for Rvalue {
    fn from(deref: Deref) -> Self {
        Self::Var(deref)
    }
}

impl<T: Into<Constant>> From<T> for Rvalue {
    fn from(constant: T) -> Self {
        Self::Constant(Box::new(constant.into()))
    }
}
