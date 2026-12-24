// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_types::{BaseType, Type};

/// A value that is known while compiling.
#[doc(alias = "ir_constant")]
#[derive(Clone, Debug)]
pub struct Constant {
    pub ty: Type,
    /// The bits of each component of a scalar, vector or matrix. 32-bit numbers stand in the low
    /// half, `true` is 1.
    pub values: [u64; 16],
    /// The elements of an array or the members of a structure.
    pub elements: Vec<Constant>,
}

impl Constant {
    /// A scalar, vector or matrix.
    pub fn new(ty: Type, values: [u64; 16]) -> Self {
        Self {
            ty,
            values,
            elements: Vec::new(),
        }
    }

    /// An array or a structure.
    pub fn aggregate(ty: Type, elements: Vec<Constant>) -> Self {
        Self {
            ty,
            values: [0; 16],
            elements,
        }
    }

    pub fn zero(ty: Type) -> Self {
        let elements = if ty.is_array() {
            let element = ty.element().map(Self::zero);
            vec![element; ty.length as usize]
                .into_iter()
                .flatten()
                .collect()
        } else if ty.is_record() {
            ty.members().iter().map(|m| Self::zero(m.ty)).collect()
        } else {
            Vec::new()
        };
        Self::aggregate(ty, elements)
    }

    fn splat(base: BaseType, bits: u64, components: u32) -> Self {
        let mut values = [0; 16];
        values[..components as usize].fill(bits);
        Self::new(Type::numeric(base, components, 1), values)
    }

    /// A vector whose components all have the same value. The others do the same for their type.
    pub fn floats(value: f32, components: u32) -> Self {
        Self::splat(BaseType::Float, value.to_bits().into(), components)
    }

    pub fn doubles(value: f64, components: u32) -> Self {
        Self::splat(BaseType::Double, value.to_bits(), components)
    }

    pub fn uints(value: u32, components: u32) -> Self {
        Self::splat(BaseType::Uint, value.into(), components)
    }

    pub fn ints(value: i32, components: u32) -> Self {
        Self::splat(BaseType::Int, (value as u32).into(), components)
    }

    pub fn uint64s(value: u64, components: u32) -> Self {
        Self::splat(BaseType::Uint64, value, components)
    }

    pub fn int64s(value: i64, components: u32) -> Self {
        Self::splat(BaseType::Int64, value as u64, components)
    }

    pub fn bools(value: bool, components: u32) -> Self {
        Self::splat(BaseType::Bool, value.into(), components)
    }

    /// One component as a scalar.
    pub fn component(&self, index: usize) -> Self {
        let mut values = [0; 16];
        values[0] = self.values[index];
        Self::new(self.ty.base_type(), values)
    }

    /// What a constructor of `ty` makes of constant arguments.
    pub fn from_values(ty: Type, list: Vec<Constant>) -> Self {
        if ty.is_array() || ty.is_record() {
            return Self::aggregate(ty, list);
        }
        let mut result = Self::zero(ty);
        let [first, rest @ ..] = list.as_slice() else {
            return result;
        };
        let rows = ty.vector_elements as usize;
        let columns = ty.matrix_columns as usize;
        if first.ty.is_scalar() && rest.is_empty() {
            if ty.is_matrix() {
                for i in 0..columns {
                    result.values[i * rows + i] = first.values[0];
                }
            } else {
                result.values[..ty.components() as usize].fill(first.values[0]);
            }
            return result;
        }
        if ty.is_matrix() && first.ty.is_matrix() {
            // The original copies 32 bits of each component here, also for `double`.
            let from = first.ty.vector_elements as usize;
            let common_columns = columns.min(first.ty.matrix_columns as usize);
            for i in 0..common_columns {
                for j in 0..rows.min(from) {
                    let bits = first.word(i * from + j);
                    result.set_word(i * rows + j, bits);
                }
            }
            for i in common_columns..columns {
                result.set_word(i * rows + i, 1f32.to_bits());
            }
            return result;
        }
        let mut next = 0;
        for value in &list {
            for i in 0..value.ty.components() as usize {
                if next == ty.components() as usize {
                    return result;
                }
                result.set_from(next, value, i);
                next += 1;
            }
        }
        result
    }

    pub fn f32(&self, index: usize) -> f32 {
        f32::from_bits(self.values[index] as u32)
    }

    pub fn f64(&self, index: usize) -> f64 {
        f64::from_bits(self.values[index])
    }

    pub fn u32(&self, index: usize) -> u32 {
        self.values[index] as u32
    }

    pub fn i32(&self, index: usize) -> i32 {
        self.values[index] as i32
    }

    pub fn u64(&self, index: usize) -> u64 {
        self.values[index]
    }

    pub fn i64(&self, index: usize) -> i64 {
        self.values[index] as i64
    }

    pub fn bool(&self, index: usize) -> bool {
        self.values[index] != 0
    }

    pub fn set_f32(&mut self, index: usize, value: f32) {
        self.values[index] = value.to_bits().into();
    }

    pub fn set_f64(&mut self, index: usize, value: f64) {
        self.values[index] = value.to_bits();
    }

    pub fn set_u32(&mut self, index: usize, value: u32) {
        self.values[index] = value.into();
    }

    pub fn set_i32(&mut self, index: usize, value: i32) {
        self.values[index] = (value as u32).into();
    }

    pub fn set_bool(&mut self, index: usize, value: bool) {
        self.values[index] = value.into();
    }

    /// The 32 bits at a position if the components stood behind each other in memory.
    pub fn word(&self, index: usize) -> u32 {
        if self.ty.is_64bit() {
            (self.values[index / 2] >> (32 * (index % 2))) as u32
        } else {
            self.values[index] as u32
        }
    }

    fn set_word(&mut self, index: usize, bits: u32) {
        if self.ty.is_64bit() {
            let shift = 32 * (index % 2);
            let value = &mut self.values[index / 2];
            *value = *value & !(0xffff_ffff << shift) | u64::from(bits) << shift;
        } else {
            self.values[index] = bits.into();
        }
    }

    #[doc(alias = "get_bool_component")]
    pub fn to_bool(&self, index: usize) -> bool {
        match self.ty.base {
            BaseType::Float => self.f32(index) as i32 != 0,
            BaseType::Double => self.f64(index) != 0.0,
            _ => self.values[index] != 0,
        }
    }

    #[doc(alias = "get_float_component")]
    pub fn to_f32(&self, index: usize) -> f32 {
        match self.ty.base {
            BaseType::Int => self.i32(index) as f32,
            BaseType::Float => self.f32(index),
            BaseType::Double => self.f64(index) as f32,
            BaseType::Int64 => self.i64(index) as f32,
            _ => self.values[index] as f32,
        }
    }

    #[doc(alias = "get_double_component")]
    pub fn to_f64(&self, index: usize) -> f64 {
        match self.ty.base {
            BaseType::Int => self.i32(index).into(),
            BaseType::Float => self.f32(index).into(),
            BaseType::Double => self.f64(index),
            BaseType::Int64 => self.i64(index) as f64,
            _ => self.values[index] as f64,
        }
    }

    #[doc(alias = "get_int_component")]
    pub fn to_i32(&self, index: usize) -> i32 {
        match self.ty.base {
            BaseType::Float => self.f32(index) as i32,
            BaseType::Double => self.f64(index) as i32,
            _ => self.i32(index),
        }
    }

    #[doc(alias = "get_uint_component")]
    pub fn to_u32(&self, index: usize) -> u32 {
        match self.ty.base {
            BaseType::Float => self.f32(index) as u32,
            BaseType::Double => self.f64(index) as u32,
            _ => self.u32(index),
        }
    }

    #[doc(alias = "get_int64_component")]
    pub fn to_i64(&self, index: usize) -> i64 {
        match self.ty.base {
            BaseType::Int => self.i32(index).into(),
            BaseType::Float => self.f32(index) as i64,
            BaseType::Double => self.f64(index) as i64,
            _ => self.i64(index),
        }
    }

    #[doc(alias = "get_uint64_component")]
    pub fn to_u64(&self, index: usize) -> u64 {
        match self.ty.base {
            BaseType::Int => i64::from(self.i32(index)) as u64,
            BaseType::Float => self.f32(index) as u64,
            BaseType::Double => self.f64(index) as u64,
            _ => self.values[index],
        }
    }

    /// Sets a component to a component of another constant, converted to the own type.
    pub fn set_from(&mut self, index: usize, from: &Self, from_index: usize) {
        self.values[index] = match self.ty.base {
            BaseType::Uint => from.to_u32(from_index).into(),
            BaseType::Int => (from.to_i32(from_index) as u32).into(),
            BaseType::Float => from.to_f32(from_index).to_bits().into(),
            BaseType::Bool => from.to_bool(from_index).into(),
            BaseType::Double => from.to_f64(from_index).to_bits(),
            BaseType::Int64 => from.to_i64(from_index) as u64,
            _ => from.to_u64(from_index),
        };
    }

    /// Writes all components of `from` behind the first `offset` ones, or all elements.
    pub fn copy_offset(&mut self, from: &Self, offset: usize) {
        if self.ty.is_array() || self.ty.is_record() {
            self.elements.clone_from(&from.elements);
            return;
        }
        for i in 0..from.ty.components() as usize {
            self.set_from(offset + i, from, i);
        }
    }

    /// Writes the components of `from` to the ones in `mask` behind the first `offset` ones.
    pub fn copy_masked_offset(&mut self, from: &Self, offset: usize, mask: u32) {
        let (offset, mask) = if self.ty.is_vector() || self.ty.is_matrix() {
            (offset, mask)
        } else {
            (0, 1)
        };
        for (id, i) in (0..4).filter(|i| mask & 1 << i != 0).enumerate() {
            self.set_from(offset + i, from, id);
        }
    }

    /// An element of an array. An index outside of the array gives the nearest one.
    #[doc(alias = "get_array_element")]
    pub fn array_element(&self, index: u32) -> Option<&Self> {
        let index = (index as i32).clamp(0, self.elements.len().saturating_sub(1) as i32);
        self.elements.get(index as usize)
    }

    fn same_component(&self, other: &Self, index: usize) -> bool {
        match self.ty.base {
            BaseType::Float => self.f32(index) == other.f32(index),
            BaseType::Double => self.f64(index) == other.f64(index),
            _ => self.values[index] == other.values[index],
        }
    }

    /// Whether type and value are the same. Compares numbers, so 0.0 is -0.0.
    pub fn has_value(&self, other: &Self) -> bool {
        self.ty == other.ty
            && (0..self.ty.components() as usize).all(|i| self.same_component(other, i))
            && self
                .elements
                .iter()
                .zip(&other.elements)
                .all(|(a, b)| a.has_value(b))
    }

    /// Whether all components of a scalar or vector have this value.
    pub fn is_value(&self, float: f32, integer: i32) -> bool {
        if !self.ty.is_scalar() && !self.ty.is_vector() {
            return false;
        }
        if self.ty.is_boolean() && !matches!(integer, 0 | 1) {
            return false;
        }
        (0..self.ty.vector_elements as usize).all(|i| match self.ty.base {
            BaseType::Float => self.f32(i) == float,
            BaseType::Double => self.f64(i) == f64::from(float),
            BaseType::Int | BaseType::Uint => self.i32(i) == integer,
            _ => self.i64(i) == i64::from(integer),
        })
    }

    pub fn is_zero(&self) -> bool {
        self.is_value(0.0, 0)
    }

    pub fn is_one(&self) -> bool {
        self.is_value(1.0, 1)
    }

    pub fn is_negative_one(&self) -> bool {
        self.is_value(-1.0, -1)
    }

    pub fn is_uint16_constant(&self) -> bool {
        self.ty.is_integer() && self.u32(0) < 1 << 16
    }
}

macro_rules! from {
    ($($ty:ident $make:ident),*) => {
        $(impl From<$ty> for Constant {
            fn from(value: $ty) -> Self {
                Self::$make(value, 1)
            }
        })*
    };
}

from!(f32 floats, f64 doubles, u32 uints, i32 ints, u64 uint64s, i64 int64s, bool bools);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors() {
        let m = Constant::from_values(Type::MAT3, vec![2f32.into()]);
        assert_eq!((m.f32(0), m.f32(1), m.f32(4)), (2.0, 0.0, 2.0));
        let m = Constant::from_values(Type::MAT4, vec![m]);
        assert_eq!((m.f32(5), m.f32(10), m.f32(15)), (2.0, 2.0, 1.0));
        let v = Constant::from_values(Type::IVEC3, vec![1.5.into(), Constant::uints(7, 4)]);
        assert_eq!([v.i32(0), v.i32(1), v.i32(2), v.i32(3)], [1, 7, 7, 0]);
    }

    #[test]
    fn values() {
        assert!(Constant::floats(-0.0, 3).is_zero());
        assert!(Constant::ints(-1, 2).is_negative_one());
        assert!(!Constant::bools(true, 1).is_negative_one());
        assert!(!Constant::from(f32::NAN).has_value(&f32::NAN.into()));
        let a = Constant::zero(Type::array(Type::VEC2, 3));
        assert_eq!(a.elements.len(), 3);
        assert!(a.array_element(u32::MAX).is_some());
    }
}
