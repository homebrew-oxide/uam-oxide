// SPDX-License-Identifier: MIT
// Copyright (c) 2009 Intel Corporation

//! The types of GLSL.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{LazyLock, Mutex};

use crate::enums::{InterpMode, MatrixLayout, Packing, Precision};
use crate::numbered_enum;

numbered_enum! {
#[doc(alias = "glsl_base_type")]
pub enum BaseType {
    Uint,
    Int,
    Float,
    Float16,
    Double,
    Uint8,
    Int8,
    Uint16,
    Int16,
    Uint64,
    Int64,
    Bool,
    Sampler,
    Image,
    AtomicUint,
    Struct,
    Interface,
    Array,
    Void,
    Subroutine,
    Function,
    Error,
}
}

impl BaseType {
    #[doc(alias = "glsl_base_type_is_16bit")]
    pub fn is_16bit(self) -> bool {
        matches!(self, Self::Float16 | Self::Uint16 | Self::Int16)
    }

    #[doc(alias = "glsl_base_type_is_64bit")]
    pub fn is_64bit(self) -> bool {
        matches!(
            self,
            Self::Double | Self::Uint64 | Self::Int64 | Self::Image | Self::Sampler
        )
    }

    #[doc(alias = "glsl_base_type_is_integer")]
    pub fn is_integer(self) -> bool {
        matches!(
            self,
            Self::Uint
                | Self::Int
                | Self::Uint64
                | Self::Int64
                | Self::Bool
                | Self::Sampler
                | Self::Image
        )
    }
}

numbered_enum! {
#[doc(alias = "glsl_sampler_dim")]
pub enum SamplerDim {
    D1,
    D2,
    D3,
    Cube,
    Rect,
    Buf,
    External,
    Ms,
    Subpass,
    SubpassMs,
}
}

/// One member of a structure or of an interface block.
#[doc(alias = "glsl_struct_field")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StructField {
    pub ty: Type,
    pub name: &'static str,
    pub location: i32,
    pub offset: i32,
    pub xfb_buffer: i32,
    pub xfb_stride: i32,
    pub interpolation: InterpMode,
    pub centroid: bool,
    pub sample: bool,
    pub matrix_layout: MatrixLayout,
    pub patch: bool,
    pub precision: Precision,
    pub memory_read_only: bool,
    pub memory_write_only: bool,
    pub memory_coherent: bool,
    pub memory_volatile: bool,
    pub memory_restrict: bool,
    /// OpenGL number of the format, 0 without one.
    pub image_format: u16,
    pub explicit_xfb_buffer: bool,
    pub implicit_sized_array: bool,
}

impl StructField {
    pub const fn new(ty: Type, name: &'static str) -> Self {
        Self {
            ty,
            name,
            location: -1,
            offset: 0,
            xfb_buffer: 0,
            xfb_stride: 0,
            interpolation: InterpMode::None,
            centroid: false,
            sample: false,
            matrix_layout: MatrixLayout::Inherited,
            patch: false,
            precision: Precision::None,
            memory_read_only: false,
            memory_write_only: false,
            memory_coherent: false,
            memory_volatile: false,
            memory_restrict: false,
            image_format: 0,
            explicit_xfb_buffer: false,
            implicit_sized_array: false,
        }
    }

    /// Everything that makes two record types different. `implicit_sized_array` is not a part of
    /// it, so the type that was made first wins.
    fn same(&self, other: &Self, match_locations: bool) -> bool {
        let key = |f: &Self| Self {
            location: if match_locations { f.location } else { 0 },
            implicit_sized_array: false,
            ..*f
        };
        key(self) == key(other)
    }
}

#[doc(alias = "glsl_function_param")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FunctionParam {
    pub ty: Type,
    pub is_in: bool,
    pub is_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fields {
    None,
    Array(Type),
    /// Members of a structure or interface block.
    Members(&'static [StructField]),
    /// The result, then the parameters.
    Params(&'static [FunctionParam]),
}

/// What is known about a [`Type`].
#[doc(alias = "glsl_type")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeData {
    pub gl_type: u32,
    pub base: BaseType,
    pub sampled: BaseType,
    pub sampler_dim: SamplerDim,
    pub sampler_shadow: bool,
    pub sampler_array: bool,
    pub packing: Packing,
    pub row_major: bool,
    /// Number of components of a vector, rows of a matrix.
    pub vector_elements: u8,
    pub matrix_columns: u8,
    /// Elements of an array (0 if it has no size), members of a record, parameters of a function.
    pub length: u32,
    pub name: &'static str,
    pub explicit_stride: u32,
    pub fields: Fields,
}

impl TypeData {
    pub(crate) const EMPTY: Self = Self {
        gl_type: 0,
        base: BaseType::Error,
        sampled: BaseType::Void,
        sampler_dim: SamplerDim::D1,
        sampler_shadow: false,
        sampler_array: false,
        packing: Packing::Std140,
        row_major: false,
        vector_elements: 0,
        matrix_columns: 0,
        length: 0,
        name: "",
        explicit_stride: 0,
        fields: Fields::None,
    };
}

/// A type. Two types are equal if they are the same object, as in the original.
#[derive(Clone, Copy)]
pub struct Type(pub(crate) &'static TypeData);

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Type {}

impl Hash for Type {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::from_ref(self.0).hash(state);
    }
}

impl fmt::Debug for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.base == BaseType::Error {
            "error"
        } else {
            self.0.name
        })
    }
}

impl std::ops::Deref for Type {
    type Target = TypeData;

    fn deref(&self) -> &TypeData {
        self.0
    }
}

macro_rules! builtin_types {
    ($($id:ident $name:ident = $kind:ident $gl:literal $base:ident $a:tt $b:tt $($rest:ident)*;)*) => {
        impl Type {
            $(pub const $id: Type = {
                static DATA: TypeData = $crate::types::builtin_types!(@$kind $name $gl $base $a $b $($rest)*);
                Type(&DATA)
            };)*
        }

        pub(crate) const NUMERIC_AND_OPAQUE: &[(&str, Type)] = &[$((stringify!($name), Type::$id)),*];
    };
    (@plain $name:ident $gl:literal $base:ident $rows:literal $columns:literal) => {
        TypeData {
            gl_type: $gl,
            base: $base,
            vector_elements: $rows,
            matrix_columns: $columns,
            name: stringify!($name),
            ..TypeData::EMPTY
        }
    };
    (@opaque $name:ident $gl:literal $base:ident $dim:ident $shadow:literal $array:ident $sampled:ident) => {
        TypeData {
            gl_type: $gl,
            base: $base,
            sampled: $sampled,
            sampler_dim: SamplerDim::$dim,
            sampler_shadow: $shadow,
            sampler_array: $array,
            vector_elements: 1,
            matrix_columns: 1,
            name: stringify!($name),
            ..TypeData::EMPTY
        }
    };
}
pub(crate) use builtin_types;

macro_rules! builtin_structs {
    ($($id:ident $name:ident = [$($ty:ident $field:ident),*];)*) => {
        impl Type {
            $(pub const $id: Type = {
                static FIELDS: &[StructField] = &[$(StructField::new(Type::$ty, stringify!($field))),*];
                static DATA: TypeData = TypeData {
                    base: Struct,
                    length: FIELDS.len() as u32,
                    name: stringify!($name),
                    fields: Fields::Members(FIELDS),
                    ..TypeData::EMPTY
                };
                Type(&DATA)
            };)*
        }

        pub(crate) const STRUCTS: &[(&str, Type)] = &[$((stringify!($name), Type::$id)),*];
    };
}
pub(crate) use builtin_structs;

/// Every type with a declaration in the compiler itself, with its name.
pub fn builtins() -> impl Iterator<Item = (&'static str, Type)> {
    crate::builtin::NUMERIC_AND_OPAQUE
        .iter()
        .chain(crate::builtin::STRUCTS)
        .copied()
}

static STORE: LazyLock<Mutex<HashSet<&'static TypeData>>> = LazyLock::new(Default::default);
static NAMES: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);

/// Types made by the shader that is being compiled, by what makes them equal.
#[derive(Default)]
struct Made {
    explicit: HashMap<String, Type>,
    arrays: HashMap<(Type, u32, u32), Type>,
    /// Records, blocks and subroutines. The key is the name.
    records: HashMap<(BaseType, &'static str), Vec<Type>>,
    functions: HashMap<Vec<FunctionParam>, Type>,
}

thread_local! {
    static MADE: RefCell<Made> = RefCell::default();
}

/// Forgets the types of the last shader. Call it before a shader is compiled.
#[doc(alias = "_mesa_glsl_release_types")]
pub fn release_types() {
    MADE.with_borrow_mut(|made| *made = Made::default());
}

/// A string that lives as long as the program. Equal strings are stored once.
pub fn intern(text: &str) -> &'static str {
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(name) = names.get(text) {
        return name;
    }
    let name: &'static str = Box::leak(text.into());
    names.insert(name);
    name
}

fn store(data: TypeData) -> Type {
    let mut types = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ty) = types.get(&data) {
        return Type(ty);
    }
    let data: &'static TypeData = Box::leak(Box::new(data));
    types.insert(data);
    Type(data)
}

/// Which conversions the language version allows without a constructor.
#[derive(Clone, Copy, Debug)]
pub struct ConversionRules {
    pub implicit: bool,
    pub int_to_uint: bool,
    pub double: bool,
}

impl ConversionRules {
    pub const ALL: Self = Self {
        implicit: true,
        int_to_uint: true,
        double: true,
    };
}

fn align(value: u32, alignment: u32) -> u32 {
    value.wrapping_add(alignment - 1) & !(alignment - 1)
}

macro_rules! vectors {
    ($($name:ident $scalar:ident $v2:ident $v3:ident $v4:ident $v8:ident $v16:ident;)*) => {
        $(pub fn $name(components: u32) -> Type {
            match components {
                1 => Type::$scalar,
                2 => Type::$v2,
                3 => Type::$v3,
                4 => Type::$v4,
                // The original counts these as entries of its table.
                5 | 8 => Type::$v8,
                6 | 16 => Type::$v16,
                _ => Type::ERROR,
            }
        })*
    };
}

impl Type {
    vectors! {
        vec FLOAT VEC2 VEC3 VEC4 VEC8 VEC16;
        f16vec FLOAT16_T F16VEC2 F16VEC3 F16VEC4 F16VEC8 F16VEC16;
        dvec DOUBLE DVEC2 DVEC3 DVEC4 DVEC8 DVEC16;
        ivec INT IVEC2 IVEC3 IVEC4 IVEC8 IVEC16;
        uvec UINT UVEC2 UVEC3 UVEC4 UVEC8 UVEC16;
        bvec BOOL BVEC2 BVEC3 BVEC4 BVEC8 BVEC16;
        i64vec INT64_T I64VEC2 I64VEC3 I64VEC4 I64VEC8 I64VEC16;
        u64vec UINT64_T U64VEC2 U64VEC3 U64VEC4 U64VEC8 U64VEC16;
        i16vec INT16_T I16VEC2 I16VEC3 I16VEC4 I16VEC8 I16VEC16;
        u16vec UINT16_T U16VEC2 U16VEC3 U16VEC4 U16VEC8 U16VEC16;
        i8vec INT8_T I8VEC2 I8VEC3 I8VEC4 I8VEC8 I8VEC16;
        u8vec UINT8_T U8VEC2 U8VEC3 U8VEC4 U8VEC8 U8VEC16;
    }

    /// The type of the elements of an array.
    pub fn element(self) -> Option<Type> {
        match self.0.fields {
            Fields::Array(element) => Some(element),
            _ => None,
        }
    }

    /// Members of a structure or block, empty for other types.
    pub fn members(self) -> &'static [StructField] {
        match self.0.fields {
            Fields::Members(members) => members,
            _ => &[],
        }
    }

    /// Result and parameters of a function type, empty for other types.
    pub fn params(self) -> &'static [FunctionParam] {
        match self.0.fields {
            Fields::Params(params) => params,
            _ => &[],
        }
    }

    /// The name as `'static`, which the field reached through a borrow is not.
    pub fn name(self) -> &'static str {
        self.0.name
    }

    pub fn components(self) -> u32 {
        u32::from(self.vector_elements) * u32::from(self.matrix_columns)
    }

    pub fn is_scalar(self) -> bool {
        self.vector_elements == 1 && self.base <= BaseType::Image
    }

    pub fn is_vector(self) -> bool {
        self.vector_elements > 1 && self.matrix_columns == 1 && self.base <= BaseType::Bool
    }

    pub fn is_matrix(self) -> bool {
        self.matrix_columns > 1
            && matches!(
                self.base,
                BaseType::Float | BaseType::Double | BaseType::Float16
            )
    }

    pub fn is_numeric(self) -> bool {
        self.base <= BaseType::Int64
    }

    pub fn is_integer(self) -> bool {
        matches!(self.base, BaseType::Uint | BaseType::Int)
    }

    pub fn is_integer_64(self) -> bool {
        matches!(self.base, BaseType::Uint64 | BaseType::Int64)
    }

    pub fn is_integer_32_64(self) -> bool {
        self.is_integer() || self.is_integer_64()
    }

    pub fn is_float(self) -> bool {
        self.base == BaseType::Float
    }

    pub fn is_double(self) -> bool {
        self.base == BaseType::Double
    }

    pub fn is_dual_slot(self) -> bool {
        self.is_64bit() && self.vector_elements > 2
    }

    pub fn is_64bit(self) -> bool {
        self.base.is_64bit()
    }

    pub fn is_16bit(self) -> bool {
        self.base.is_16bit()
    }

    pub fn is_boolean(self) -> bool {
        self.base == BaseType::Bool
    }

    pub fn is_sampler(self) -> bool {
        self.base == BaseType::Sampler
    }

    pub fn is_image(self) -> bool {
        self.base == BaseType::Image
    }

    pub fn is_array(self) -> bool {
        self.base == BaseType::Array
    }

    pub fn is_array_of_arrays(self) -> bool {
        self.element().is_some_and(Type::is_array)
    }

    pub fn is_record(self) -> bool {
        self.base == BaseType::Struct
    }

    pub fn is_interface(self) -> bool {
        self.base == BaseType::Interface
    }

    pub fn is_void(self) -> bool {
        self.base == BaseType::Void
    }

    pub fn is_error(self) -> bool {
        self.base == BaseType::Error
    }

    pub fn is_subroutine(self) -> bool {
        self.base == BaseType::Subroutine
    }

    pub fn is_atomic_uint(self) -> bool {
        self.base == BaseType::AtomicUint
    }

    pub fn is_anonymous(self) -> bool {
        self.name.starts_with("#anon")
    }

    pub fn is_unsized_array(self) -> bool {
        self.is_array() && self.length == 0
    }

    /// Elements of an array, -1 for other types.
    pub fn array_size(self) -> i32 {
        if self.is_array() {
            self.length as i32
        } else {
            -1
        }
    }

    /// Whether `test` is true for the type, or for what an array or record is made of.
    fn contains(self, test: fn(Type) -> bool) -> bool {
        match self.0.fields {
            Fields::Array(element) => element.contains(test),
            Fields::Members(members) => members.iter().any(|f| f.ty.contains(test)),
            _ => test(self),
        }
    }

    pub fn contains_sampler(self) -> bool {
        self.contains(Type::is_sampler)
    }

    pub fn contains_image(self) -> bool {
        self.contains(Type::is_image)
    }

    pub fn contains_integer(self) -> bool {
        self.contains(Type::is_integer)
    }

    pub fn contains_double(self) -> bool {
        self.contains(Type::is_double)
    }

    pub fn contains_64bit(self) -> bool {
        self.contains(Type::is_64bit)
    }

    pub fn contains_opaque(self) -> bool {
        self.contains(|t| {
            matches!(
                t.base,
                BaseType::Sampler | BaseType::Image | BaseType::AtomicUint
            )
        })
    }

    pub fn contains_subroutine(self) -> bool {
        self.contains(Type::is_subroutine)
    }

    pub fn contains_array(self) -> bool {
        match self.0.fields {
            Fields::Members(members) => members.iter().any(|f| f.ty.contains_array()),
            _ => self.is_array(),
        }
    }

    #[doc(alias = "get_base_type")]
    pub fn base_type(self) -> Type {
        match self.base {
            BaseType::Uint => Type::UINT,
            BaseType::Uint16 => Type::UINT16_T,
            BaseType::Uint8 => Type::UINT8_T,
            BaseType::Int => Type::INT,
            BaseType::Int16 => Type::INT16_T,
            BaseType::Int8 => Type::INT8_T,
            BaseType::Float => Type::FLOAT,
            BaseType::Float16 => Type::FLOAT16_T,
            BaseType::Double => Type::DOUBLE,
            BaseType::Bool => Type::BOOL,
            BaseType::Uint64 => Type::UINT64_T,
            BaseType::Int64 => Type::INT64_T,
            _ => Type::ERROR,
        }
    }

    #[doc(alias = "get_scalar_type")]
    pub fn scalar_type(self) -> Type {
        let ty = self.without_array();
        let scalar = ty.base_type();
        if scalar.is_error() { ty } else { scalar }
    }

    pub fn without_array(self) -> Type {
        let mut ty = self;
        while let Some(element) = ty.element() {
            ty = element;
        }
        ty
    }

    /// Number of innermost elements, 0 if the type is no array.
    pub fn arrays_of_arrays_size(self) -> u32 {
        let Some(mut ty) = self.element() else {
            return 0;
        };
        let mut size = self.length;
        while let Some(element) = ty.element() {
            size = size.wrapping_mul(ty.length);
            ty = element;
        }
        size
    }

    pub fn atomic_size(self) -> u32 {
        match self.element() {
            _ if self.is_atomic_uint() => 4,
            Some(element) => self.length.wrapping_mul(element.atomic_size()),
            None => 0,
        }
    }

    pub fn contains_atomic(self) -> bool {
        self.atomic_size() > 0
    }

    /// The type of one row of a matrix.
    pub fn row_type(self) -> Type {
        if !self.is_matrix() {
            return Type::ERROR;
        }
        let stride = if self.row_major {
            0
        } else {
            self.explicit_stride
        };
        Type::instance(self.base, u32::from(self.matrix_columns), 1, stride, false)
    }

    /// The type of one column of a matrix.
    pub fn column_type(self) -> Type {
        if !self.is_matrix() {
            return Type::ERROR;
        }
        let stride = if self.row_major {
            self.explicit_stride
        } else {
            0
        };
        Type::instance(self.base, u32::from(self.vector_elements), 1, stride, false)
    }

    pub fn field_type(self, name: &str) -> Type {
        self.members()
            .iter()
            .find(|f| f.name == name)
            .map_or(Type::ERROR, |f| f.ty)
    }

    pub fn field_index(self, name: &str) -> Option<usize> {
        self.members().iter().position(|f| f.name == name)
    }

    #[doc(alias = "get_internal_ifc_packing")]
    pub fn internal_ifc_packing(self, std430_supported: bool) -> Packing {
        match self.packing {
            Packing::Std140 => Packing::Std140,
            Packing::Shared | Packing::Packed if !std430_supported => Packing::Std140,
            _ => Packing::Std430,
        }
    }

    /// The scalar, vector or matrix type with these sizes, [`Type::ERROR`] if there is none.
    #[doc(alias = "get_instance")]
    pub fn instance(
        base: BaseType,
        rows: u32,
        columns: u32,
        explicit_stride: u32,
        row_major: bool,
    ) -> Type {
        if base == BaseType::Void {
            return Type::VOID;
        }
        if explicit_stride > 0 {
            let bare = Type::instance(base, rows, columns, 0, false);
            let name = format!(
                "{}x{explicit_stride}B{}",
                bare.name,
                if row_major { "RM" } else { "" }
            );
            return MADE.with_borrow_mut(|made| {
                *made.explicit.entry(name).or_insert_with_key(|name| {
                    store(TypeData {
                        name: intern(name),
                        explicit_stride,
                        row_major,
                        ..(*bare).clone()
                    })
                })
            });
        }
        if columns == 1 {
            return match base {
                BaseType::Uint => Type::uvec(rows),
                BaseType::Int => Type::ivec(rows),
                BaseType::Float => Type::vec(rows),
                BaseType::Float16 => Type::f16vec(rows),
                BaseType::Double => Type::dvec(rows),
                BaseType::Bool => Type::bvec(rows),
                BaseType::Uint64 => Type::u64vec(rows),
                BaseType::Int64 => Type::i64vec(rows),
                BaseType::Uint16 => Type::u16vec(rows),
                BaseType::Int16 => Type::i16vec(rows),
                BaseType::Uint8 => Type::u8vec(rows),
                BaseType::Int8 => Type::i8vec(rows),
                _ => Type::ERROR,
            };
        }
        macro_rules! matrices {
            ($m22:ident $m23:ident $m24:ident $m32:ident $m33:ident $m34:ident $m42:ident $m43:ident $m44:ident) => {
                match (columns, rows) {
                    (2, 2) => Type::$m22,
                    (2, 3) => Type::$m23,
                    (2, 4) => Type::$m24,
                    (3, 2) => Type::$m32,
                    (3, 3) => Type::$m33,
                    (3, 4) => Type::$m34,
                    (4, 2) => Type::$m42,
                    (4, 3) => Type::$m43,
                    (4, 4) => Type::$m44,
                    _ => Type::ERROR,
                }
            };
        }
        match base {
            BaseType::Double => {
                matrices!(DMAT2 DMAT2X3 DMAT2X4 DMAT3X2 DMAT3 DMAT3X4 DMAT4X2 DMAT4X3 DMAT4)
            }
            BaseType::Float => matrices!(MAT2 MAT2X3 MAT2X4 MAT3X2 MAT3 MAT3X4 MAT4X2 MAT4X3 MAT4),
            BaseType::Float16 => {
                matrices!(F16MAT2 F16MAT2X3 F16MAT2X4 F16MAT3X2 F16MAT3 F16MAT3X4 F16MAT4X2 F16MAT4X3 F16MAT4)
            }
            _ => Type::ERROR,
        }
    }

    /// Shorthand of [`Type::instance`] for the types without an explicit stride.
    pub fn numeric(base: BaseType, rows: u32, columns: u32) -> Type {
        Type::instance(base, rows, columns, 0, false)
    }

    fn opaque(
        base: BaseType,
        dim: SamplerDim,
        shadow: bool,
        array: bool,
        sampled: BaseType,
    ) -> Type {
        crate::builtin::NUMERIC_AND_OPAQUE
            .iter()
            .map(|&(_, ty)| ty)
            .find(|t| {
                t.base == base
                    && t.sampled == sampled
                    && t.sampler_dim == dim
                    && t.sampler_shadow == shadow
                    && t.sampler_array == array
            })
            .unwrap_or(Type::ERROR)
    }

    #[doc(alias = "get_sampler_instance")]
    pub fn sampler_instance(dim: SamplerDim, shadow: bool, array: bool, sampled: BaseType) -> Type {
        match sampled {
            BaseType::Float | BaseType::Int | BaseType::Uint => {
                Type::opaque(BaseType::Sampler, dim, shadow, array, sampled)
            }
            _ => Type::ERROR,
        }
    }

    #[doc(alias = "get_image_instance")]
    pub fn image_instance(dim: SamplerDim, array: bool, sampled: BaseType) -> Type {
        let array = match dim {
            // The original does not look at the flag for these.
            SamplerDim::Subpass | SamplerDim::SubpassMs => false,
            SamplerDim::D3 if sampled == BaseType::Float => false,
            _ => array,
        };
        match sampled {
            BaseType::Float | BaseType::Int | BaseType::Uint => {
                Type::opaque(BaseType::Image, dim, false, array, sampled)
            }
            _ => Type::ERROR,
        }
    }

    #[doc(alias = "get_array_instance")]
    pub fn array_instance(element: Type, length: u32, explicit_stride: u32) -> Type {
        MADE.with_borrow_mut(|made| {
            *made
                .arrays
                .entry((element, length, explicit_stride))
                .or_insert_with(|| {
                    // The size of the outermost array stands first.
                    let name = match element.name.find('[') {
                        _ if length == 0 => format!("{}[]", element.name),
                        Some(at) => {
                            format!("{}[{length}]{}", &element.name[..at], &element.name[at..])
                        }
                        None => format!("{}[{length}]", element.name),
                    };
                    store(TypeData {
                        gl_type: element.gl_type,
                        base: BaseType::Array,
                        length,
                        name: intern(&name),
                        explicit_stride,
                        fields: Fields::Array(element),
                        ..TypeData::EMPTY
                    })
                })
        })
    }

    /// An array without an explicit stride.
    pub fn array(element: Type, length: u32) -> Type {
        Type::array_instance(element, length, 0)
    }

    fn record(data: TypeData) -> Type {
        MADE.with_borrow_mut(|made| {
            let same_name = made.records.entry((data.base, data.name)).or_default();
            if let Some(&ty) = same_name.iter().find(|ty| ty.0.same_record(&data, true)) {
                return ty;
            }
            let ty = store(data);
            same_name.push(ty);
            ty
        })
    }

    #[doc(alias = "get_record_instance")]
    pub fn record_instance(fields: &[StructField], name: &str) -> Type {
        Type::record(TypeData {
            base: BaseType::Struct,
            length: fields.len() as u32,
            name: intern(name),
            fields: Fields::Members(intern_members(fields)),
            ..TypeData::EMPTY
        })
    }

    #[doc(alias = "get_interface_instance")]
    pub fn interface_instance(
        fields: &[StructField],
        packing: Packing,
        row_major: bool,
        name: &str,
    ) -> Type {
        Type::record(TypeData {
            base: BaseType::Interface,
            packing,
            row_major,
            length: fields.len() as u32,
            name: intern(name),
            fields: Fields::Members(intern_members(fields)),
            ..TypeData::EMPTY
        })
    }

    #[doc(alias = "get_subroutine_instance")]
    pub fn subroutine_instance(name: &str) -> Type {
        Type::record(TypeData {
            base: BaseType::Subroutine,
            vector_elements: 1,
            matrix_columns: 1,
            name: intern(name),
            ..TypeData::EMPTY
        })
    }

    #[doc(alias = "get_function_instance")]
    pub fn function_instance(result: Type, params: &[FunctionParam]) -> Type {
        let mut all = vec![FunctionParam {
            ty: result,
            is_in: false,
            is_out: true,
        }];
        all.extend_from_slice(params);
        MADE.with_borrow_mut(|made| {
            *made.functions.entry(all).or_insert_with_key(|all| {
                store(TypeData {
                    base: BaseType::Function,
                    length: params.len() as u32,
                    fields: Fields::Params(intern_params(all)),
                    ..TypeData::EMPTY
                })
            })
        })
    }

    #[doc(alias = "record_compare")]
    pub fn same_record(self, other: Type, match_locations: bool) -> bool {
        self.0.same_record(other.0, match_locations)
    }

    /// The type of `a * b` if one of them is a matrix.
    #[doc(alias = "get_mul_type")]
    pub fn mul_type(a: Type, b: Type) -> Type {
        if a == b {
            return a;
        }
        let rows = |t: Type| u32::from(t.vector_elements);
        match (a.is_matrix(), b.is_matrix()) {
            (true, true) if a.row_type() == b.column_type() => {
                Type::numeric(a.base, rows(a.column_type()), rows(b.row_type()))
            }
            (true, false) if a.row_type() == b => Type::numeric(a.base, rows(a.column_type()), 1),
            (false, true) if a == b.column_type() => Type::numeric(a.base, rows(b.row_type()), 1),
            _ => Type::ERROR,
        }
    }

    /// Without `rules` everything that some version allows is allowed.
    pub fn can_implicitly_convert_to(self, desired: Type, rules: Option<ConversionRules>) -> bool {
        let rules = rules.unwrap_or(ConversionRules::ALL);
        if self == desired {
            return true;
        }
        if !rules.implicit
            || self.matrix_columns > 1
            || desired.matrix_columns > 1
            || self.vector_elements != desired.vector_elements
        {
            return false;
        }
        if desired.is_float() && self.is_integer() {
            return true;
        }
        if rules.int_to_uint && desired.base == BaseType::Uint && self.base == BaseType::Int {
            return true;
        }
        rules.double
            && !self.is_double()
            && desired.is_double()
            && (self.is_float() || self.is_integer())
    }

    pub fn component_slots(self) -> u32 {
        match self.base {
            BaseType::Double | BaseType::Uint64 | BaseType::Int64 => 2 * self.components(),
            base if base <= BaseType::Bool => self.components(),
            BaseType::Struct | BaseType::Interface => self
                .members()
                .iter()
                .fold(0, |n: u32, f| n.wrapping_add(f.ty.component_slots())),
            BaseType::Array => self
                .length
                .wrapping_mul(self.element().map_or(0, Type::component_slots)),
            BaseType::Sampler | BaseType::Image => 2,
            BaseType::Subroutine => 1,
            _ => 0,
        }
    }

    /// Uniform locations before the member `length` of a structure.
    pub fn record_location_offset(self, length: u32) -> u32 {
        let ty = self.without_array();
        if !ty.is_record() {
            return 0;
        }
        let mut offset = 0u32;
        for field in ty.members().iter().take(length as usize) {
            let inner = field.ty.without_array();
            offset = offset.wrapping_add(if inner.is_record() {
                let n = inner.record_location_offset(inner.length);
                if field.ty.is_array() {
                    field.ty.arrays_of_arrays_size().wrapping_mul(n)
                } else {
                    n
                }
            } else {
                // The innermost array takes one location.
                let (mut ty, mut count) = (field.ty, 1u32);
                while let Some(element) = ty.element().filter(|e| e.is_array()) {
                    count = count.wrapping_mul(ty.length);
                    ty = element;
                }
                count
            });
        }
        offset
    }

    pub fn uniform_locations(self) -> u32 {
        match self.0.fields {
            Fields::Members(members) => members
                .iter()
                .fold(0, |n: u32, f| n.wrapping_add(f.ty.uniform_locations())),
            Fields::Array(element) => self.length.wrapping_mul(element.uniform_locations()),
            _ => u32::from(self.base <= BaseType::Image || self.is_subroutine()),
        }
    }

    pub fn varying_count(self) -> u32 {
        match self.0.fields {
            Fields::Members(members) => members
                .iter()
                .fold(0, |n: u32, f| n.wrapping_add(f.ty.varying_count())),
            Fields::Array(element) => {
                let inner = self.without_array();
                if inner.is_record() || inner.is_interface() || element.is_array() {
                    self.length.wrapping_mul(element.varying_count())
                } else {
                    element.varying_count()
                }
            }
            _ => u32::from(self.base <= BaseType::Bool),
        }
    }

    pub fn count_attribute_slots(self, is_gl_vertex_input: bool) -> u32 {
        let columns = u32::from(self.matrix_columns);
        match self.0.fields {
            Fields::Members(members) => members.iter().fold(0, |n: u32, f| {
                n.wrapping_add(f.ty.count_attribute_slots(is_gl_vertex_input))
            }),
            Fields::Array(element) => self
                .length
                .wrapping_mul(element.count_attribute_slots(is_gl_vertex_input)),
            _ => match self.base {
                BaseType::Double | BaseType::Uint64 | BaseType::Int64
                    if self.vector_elements > 2 && !is_gl_vertex_input =>
                {
                    columns * 2
                }
                base if base <= BaseType::Image => columns,
                BaseType::Subroutine => 1,
                _ => 0,
            },
        }
    }

    /// Components of the coordinate for this kind of sampler or image.
    pub fn coordinate_components(self) -> u32 {
        let size = match self.sampler_dim {
            SamplerDim::D3 | SamplerDim::Cube => 3,
            SamplerDim::D1 | SamplerDim::Buf | SamplerDim::SubpassMs => 1,
            _ => 2,
        };
        // The layer of a cube array image is a part of the face index.
        size + u32::from(
            self.sampler_array && !(self.is_image() && self.sampler_dim == SamplerDim::Cube),
        )
    }

    /// Bytes of one component in memory.
    fn unit(self) -> u32 {
        if self.is_64bit() { 8 } else { 4 }
    }

    fn vector_alignment(self) -> Option<u32> {
        (self.is_scalar() || self.is_vector()).then(|| match self.vector_elements {
            1 => self.unit(),
            2 => 2 * self.unit(),
            _ => 4 * self.unit(),
        })
    }

    /// A matrix is stored as an array of its columns or rows.
    fn matrix_vectors(self, row_major: bool) -> (Type, u32) {
        let (rows, columns) = (
            u32::from(self.vector_elements),
            u32::from(self.matrix_columns),
        );
        if row_major {
            (Type::numeric(self.base, columns, 1), rows)
        } else {
            (Type::numeric(self.base, rows, 1), columns)
        }
    }

    pub fn std140_base_alignment(self, row_major: bool) -> u32 {
        if let Some(alignment) = self.vector_alignment() {
            return alignment;
        }
        match self.0.fields {
            Fields::Array(element) if element.is_array() || element.is_record() => {
                element.std140_base_alignment(row_major)
            }
            Fields::Array(element) => element.std140_base_alignment(row_major).max(16),
            Fields::Members(members) => members
                .iter()
                .map(|f| {
                    f.ty.std140_base_alignment(f.matrix_layout.row_major(row_major))
                })
                .fold(16, u32::max),
            _ if self.is_matrix() => self
                .matrix_vectors(row_major)
                .0
                .std140_base_alignment(false)
                .max(16),
            _ => u32::MAX,
        }
    }

    pub fn std140_size(self, row_major: bool) -> u32 {
        if self.is_scalar() || self.is_vector() {
            return u32::from(self.vector_elements) * self.unit();
        }
        let inner = self.without_array();
        let count = if self.is_array() {
            self.arrays_of_arrays_size()
        } else {
            1
        };
        if inner.is_matrix() {
            let (vector, vectors) = inner.matrix_vectors(row_major);
            return count
                .wrapping_mul(vectors)
                .wrapping_mul(vector.std140_base_alignment(false).max(16));
        }
        if self.is_array() {
            return count.wrapping_mul(if inner.is_record() {
                inner.std140_size(row_major)
            } else {
                inner.std140_base_alignment(row_major).max(16)
            });
        }
        let members = self.members();
        let (mut size, mut max_align) = (0u32, 0);
        for (i, field) in members.iter().enumerate() {
            let row_major = field.matrix_layout.row_major(row_major);
            let alignment = field.ty.std140_base_alignment(row_major);
            // The last member of a storage block may have no size.
            if field.ty.is_unsized_array() {
                continue;
            }
            size = align(size, alignment).wrapping_add(field.ty.std140_size(row_major));
            max_align = max_align.max(alignment);
            if field.ty.is_record() && i + 1 < members.len() {
                size = align(size, 16);
            }
        }
        align(size, max_align.max(16))
    }

    pub fn std430_base_alignment(self, row_major: bool) -> u32 {
        if let Some(alignment) = self.vector_alignment() {
            return alignment;
        }
        match self.0.fields {
            Fields::Array(element) => element.std430_base_alignment(row_major),
            Fields::Members(members) => members
                .iter()
                .map(|f| {
                    f.ty.std430_base_alignment(f.matrix_layout.row_major(row_major))
                })
                .fold(0, u32::max),
            _ if self.is_matrix() => self
                .matrix_vectors(row_major)
                .0
                .std430_base_alignment(false),
            _ => u32::MAX,
        }
    }

    pub fn std430_array_stride(self, row_major: bool) -> u32 {
        if self.is_vector() && self.vector_elements == 3 {
            4 * self.unit()
        } else {
            self.std430_size(row_major)
        }
    }

    pub fn std430_size(self, row_major: bool) -> u32 {
        if self.is_scalar() || self.is_vector() {
            return u32::from(self.vector_elements) * self.unit();
        }
        let inner = self.without_array();
        let count = if self.is_array() {
            self.arrays_of_arrays_size()
        } else {
            1
        };
        if inner.is_matrix() {
            let (vector, vectors) = inner.matrix_vectors(row_major);
            return count
                .wrapping_mul(vectors)
                .wrapping_mul(vector.std430_base_alignment(false));
        }
        if self.is_array() {
            return count.wrapping_mul(if inner.is_record() {
                inner.std430_size(row_major)
            } else {
                inner.std430_base_alignment(row_major)
            });
        }
        let (mut size, mut max_align) = (0u32, 1);
        for field in self.members() {
            let row_major = field.matrix_layout.row_major(row_major);
            let alignment = field.ty.std430_base_alignment(row_major);
            size = align(size, alignment).wrapping_add(field.ty.std430_size(row_major));
            max_align = max_align.max(alignment);
        }
        align(size, max_align)
    }
}

impl TypeData {
    fn same_record(&self, other: &Self, match_locations: bool) -> bool {
        let members = |t: &Self| match t.fields {
            Fields::Members(members) => members,
            _ => &[],
        };
        self.length == other.length
            && self.packing == other.packing
            && self.row_major == other.row_major
            && self.name == other.name
            && members(self)
                .iter()
                .zip(members(other))
                .all(|(a, b)| a.same(b, match_locations))
    }
}

static MEMBERS: LazyLock<Mutex<HashSet<&'static [StructField]>>> = LazyLock::new(Default::default);
static PARAMS: LazyLock<Mutex<HashSet<&'static [FunctionParam]>>> = LazyLock::new(Default::default);

fn intern_members(members: &[StructField]) -> &'static [StructField] {
    intern_slice(&MEMBERS, members)
}

fn intern_params(params: &[FunctionParam]) -> &'static [FunctionParam] {
    intern_slice(&PARAMS, params)
}

fn intern_slice<T: Copy + Eq + Hash>(
    set: &Mutex<HashSet<&'static [T]>>,
    items: &[T],
) -> &'static [T] {
    let mut set = set.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = set.get(items) {
        return known;
    }
    let items: &'static [T] = Box::leak(items.into());
    set.insert(items);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_arrays() {
        let inner = Type::array(Type::VEC4, 3);
        assert_eq!(inner.name, "vec4[3]");
        assert_eq!(Type::array(inner, 2).name, "vec4[2][3]");
        assert_eq!(Type::array(Type::FLOAT, 0).name, "float[]");
        assert_eq!(Type::array(Type::VEC4, 3), inner);
        assert_eq!(Type::array(inner, 2).arrays_of_arrays_size(), 6);
    }

    #[test]
    fn records_compare_by_content() {
        let mut fields = [
            StructField::new(Type::MAT3, "m"),
            StructField::new(Type::FLOAT, "f"),
        ];
        let first = Type::record_instance(&fields, "S");
        assert_eq!(Type::record_instance(&fields, "S"), first);
        assert_ne!(Type::record_instance(&fields, "T"), first);
        fields[1].implicit_sized_array = true;
        assert_eq!(Type::record_instance(&fields, "S"), first);
        fields[1].location = 3;
        let moved = Type::record_instance(&fields, "S");
        assert_ne!(moved, first);
        assert!(moved.same_record(first, false));
    }

    #[test]
    fn sizes_of_blocks() {
        let fields = [
            StructField::new(Type::FLOAT, "a"),
            StructField::new(Type::VEC3, "b"),
            StructField::new(Type::MAT3, "c"),
            StructField::new(Type::array(Type::FLOAT, 3), "d"),
        ];
        let block = Type::interface_instance(&fields, Packing::Std140, false, "B");
        assert_eq!(block.std140_size(false), 128);
        assert_eq!(block.std430_size(false), 96);
        assert_eq!(Type::MAT4X3.std140_size(true), 48);
        assert_eq!(Type::DVEC3.count_attribute_slots(false), 2);
        assert_eq!(Type::DVEC3.count_attribute_slots(true), 1);
    }

    #[test]
    fn samplers_and_images() {
        use BaseType::*;
        assert_eq!(
            Type::sampler_instance(SamplerDim::D2, true, true, Float),
            Type::SAMPLER2DARRAYSHADOW
        );
        assert_eq!(
            Type::sampler_instance(SamplerDim::D2, true, false, Int),
            Type::ERROR
        );
        assert_eq!(
            Type::sampler_instance(SamplerDim::D3, false, true, Float),
            Type::ERROR
        );
        assert_eq!(
            Type::image_instance(SamplerDim::Cube, true, Uint),
            Type::UIMAGECUBEARRAY
        );
        assert_eq!(Type::IMAGECUBEARRAY.coordinate_components(), 3);
        assert_eq!(Type::SAMPLERCUBEARRAY.coordinate_components(), 4);
    }

    #[test]
    fn products() {
        assert_eq!(Type::mul_type(Type::MAT2X3, Type::MAT4X2), Type::MAT4X3);
        assert_eq!(Type::mul_type(Type::VEC3, Type::MAT2X3), Type::VEC2);
        assert_eq!(Type::mul_type(Type::MAT2X3, Type::VEC3), Type::ERROR);
    }
}
