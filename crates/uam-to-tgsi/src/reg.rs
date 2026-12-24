// SPDX-License-Identifier: MIT
// Copyright (C) 2005-2007  Brian Paul   All Rights Reserved.
// Copyright (C) 2008  VMware, Inc.   All Rights Reserved.
// Copyright © 2010 Intel Corporation
// Copyright © 2011 Bryan Cain

use uam_tgsi::mask;
use uam_types::{BaseType, Type};

/// Where a register is, before TGSI declares it.
#[doc(alias = "gl_register_file")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum File {
    #[default]
    Undefined,
    Temporary,
    /// Temporaries that are read or written as an array.
    Array,
    Input,
    Output,
    /// A state of the driver in the list of parameters.
    StateVar,
    /// A constant in the list of parameters, or a uniform block if there is a second index.
    Constant,
    Uniform,
    Address,
    SystemValue,
    Immediate,
    Sampler,
    Image,
    Buffer,
    Memory,
}

impl File {
    #[doc(alias = "PROGRAM_ANY_CONST")]
    pub fn is_parameter(self) -> bool {
        matches!(self, Self::StateVar | Self::Constant | Self::Uniform)
    }
}

/// Which component of a register each component of an operand is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swizzle(pub [u8; 4]);

impl Swizzle {
    #[doc(alias = "SWIZZLE_NOOP")]
    pub const XYZW: Self = Self([0, 1, 2, 3]);
    pub const X: Self = Self([0; 4]);
    pub const Y: Self = Self([1; 4]);
    pub const Z: Self = Self([2; 4]);
    pub const W: Self = Self([3; 4]);
    /// The first 64-bit number of a register.
    pub const XYXY: Self = Self([0, 1, 0, 1]);
    /// The second 64-bit number of a register.
    pub const ZWZW: Self = Self([2, 3, 2, 3]);

    /// Repeats the last component of a vector with this many.
    #[doc(alias = "swizzle_for_size")]
    pub fn for_size(size: u32) -> Self {
        let last = size.clamp(1, 4) as u8 - 1;
        Self([0, 1, 2, 3].map(|c: u8| c.min(last)))
    }

    #[doc(alias = "swizzle_for_type")]
    fn for_type(ty: Type, component: u8) -> Self {
        let ty = ty.without_array();
        let size = if ty.is_scalar() || ty.is_vector() || ty.is_matrix() {
            ty.vector_elements.into()
        } else {
            4
        };
        Self::for_size(size).shifted(component)
    }

    pub fn splat(component: u8) -> Self {
        Self([component; 4])
    }

    #[doc(alias = "GET_SWZ")]
    pub fn get(self, i: usize) -> u8 {
        self.0[i]
    }

    pub fn shifted(self, components: u8) -> Self {
        Self(self.0.map(|c| c + components))
    }

    /// Only the component `i`.
    pub fn scalar(self, i: usize) -> Self {
        Self::splat(self.0[i])
    }
}

/// An operand.
#[doc(alias = "st_src_reg")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Src {
    pub file: File,
    pub index: i32,
    /// The first index of a register with two, for example the vertex or the uniform block.
    pub index2: Option<i16>,
    pub ty: BaseType,
    pub swizzle: Swizzle,
    pub negate: bool,
    pub abs: bool,
    /// This is the second register of a 64-bit vector.
    pub double_reg2: bool,
    /// Inputs of the vertex shader have only one slot for a 64-bit vector.
    pub is_double_vertex_input: bool,
    pub array_id: u32,
    /// Is added to `index`.
    pub reladdr: Option<Box<Self>>,
    /// Is added to `index2`.
    pub reladdr2: Option<Box<Self>>,
}

impl Default for Src {
    #[doc(alias = "st_src_reg::reset")]
    fn default() -> Self {
        Self {
            file: File::Undefined,
            index: 0,
            index2: None,
            ty: BaseType::Error,
            swizzle: Swizzle::X,
            negate: false,
            abs: false,
            double_reg2: false,
            is_double_vertex_input: false,
            array_id: 0,
            reladdr: None,
            reladdr2: None,
        }
    }
}

impl Src {
    /// Reads all four components.
    pub fn new(file: File, index: i32, ty: BaseType) -> Self {
        Self {
            file,
            index,
            ty,
            swizzle: Swizzle::XYZW,
            ..Self::default()
        }
    }

    /// Reads as many components as the type has, from `component` on.
    pub fn with_type(file: File, index: i32, ty: Type, component: u8, array_id: u32) -> Self {
        Self {
            swizzle: Swizzle::for_type(ty, component),
            array_id,
            ..Self::new(file, index, ty.base)
        }
    }

    #[doc(alias = "undef_src")]
    pub fn undefined() -> Self {
        Self::new(File::Undefined, 0, BaseType::Error)
    }

    pub fn swizzled(mut self, swizzle: Swizzle) -> Self {
        self.swizzle = swizzle;
        self
    }

    pub fn with_ty(mut self, ty: BaseType) -> Self {
        self.ty = ty;
        self
    }

    pub fn negated(mut self) -> Self {
        self.negate = !self.negate;
        self
    }

    #[doc(alias = "get_abs")]
    pub fn absolute(mut self) -> Self {
        self.negate = false;
        self.abs = true;
        self
    }

    pub fn is_indirect(&self) -> bool {
        self.reladdr.is_some() || self.reladdr2.is_some()
    }

    /// The registers with addresses of this one.
    pub fn addresses(&self) -> impl Iterator<Item = &Self> {
        self.reladdr
            .as_deref()
            .into_iter()
            .chain(self.reladdr2.as_deref())
    }
}

/// The place for a result.
#[doc(alias = "st_dst_reg")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dst {
    pub file: File,
    pub index: i32,
    pub index2: Option<i16>,
    pub ty: BaseType,
    pub write_mask: u8,
    pub array_id: u32,
    pub reladdr: Option<Box<Src>>,
    pub reladdr2: Option<Box<Src>>,
}

impl Dst {
    /// The mask is the one that the original gives to instructions without a result.
    #[doc(alias = "undef_dst")]
    pub fn undefined() -> Self {
        Self {
            file: File::Undefined,
            index: 0,
            index2: None,
            ty: BaseType::Error,
            write_mask: mask::W,
            array_id: 0,
            reladdr: None,
            reladdr2: None,
        }
    }

    pub fn address(index: i32) -> Self {
        Self {
            file: File::Address,
            index,
            ty: BaseType::Float,
            write_mask: mask::X,
            ..Self::undefined()
        }
    }

    pub fn masked(mut self, write_mask: u8) -> Self {
        self.write_mask = write_mask;
        self
    }

    pub fn is_indirect(&self) -> bool {
        self.reladdr.is_some() || self.reladdr2.is_some()
    }

    /// The registers with addresses of this one.
    pub fn addresses(&self) -> impl Iterator<Item = &Src> {
        self.reladdr
            .as_deref()
            .into_iter()
            .chain(self.reladdr2.as_deref())
    }
}

/// Writes all components of the register.
impl From<Src> for Dst {
    fn from(src: Src) -> Self {
        Self {
            file: src.file,
            index: src.index,
            index2: src.index2,
            ty: src.ty,
            write_mask: mask::XYZW,
            array_id: src.array_id,
            reladdr: src.reladdr,
            reladdr2: src.reladdr2,
        }
    }
}

/// Reads all components of the register.
impl From<Dst> for Src {
    fn from(dst: Dst) -> Self {
        Self {
            index2: dst.index2,
            array_id: dst.array_id,
            reladdr: dst.reladdr,
            reladdr2: dst.reladdr2,
            ..Self::new(dst.file, dst.index, dst.ty)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swizzles() {
        assert_eq!(Swizzle::for_size(2), Swizzle([0, 1, 1, 1]));
        assert_eq!(Swizzle::for_type(Type::VEC2, 2), Swizzle([2, 3, 3, 3]));
        assert_eq!(
            Swizzle::for_type(Type::array(Type::FLOAT, 3), 0),
            Swizzle::X
        );
    }
}
