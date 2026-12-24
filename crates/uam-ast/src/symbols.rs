// SPDX-License-Identifier: MIT
// Copyright (c) 2008-2010 Intel Corporation

use std::collections::HashMap;

use uam_types::{Precision, Stage, Type};

use crate::{Extension, State};

/// Names with what they stand for. An inner scope hides the names of the outer ones.
#[doc(alias = "_mesa_symbol_table")]
#[derive(Debug)]
struct Scopes<T> {
    /// The meanings of a name with the depth of their scopes, innermost last.
    names: HashMap<&'static str, Vec<(usize, T)>>,
    /// The names of each open scope.
    open: Vec<Vec<&'static str>>,
}

impl<T> Scopes<T> {
    fn new() -> Self {
        Self {
            names: HashMap::new(),
            open: vec![Vec::new()],
        }
    }

    fn push(&mut self) {
        self.open.push(Vec::new());
    }

    fn pop(&mut self) {
        for name in self.open.pop().into_iter().flatten() {
            if let Some(meanings) = self.names.get_mut(name) {
                meanings.pop();
            }
        }
    }

    /// Returns `false` if the innermost scope has the name already.
    fn add(&mut self, name: &'static str, meaning: T) -> bool {
        if self.in_this_scope(name) {
            return false;
        }
        let depth = self.open.len();
        self.names.entry(name).or_default().push((depth, meaning));
        if let Some(scope) = self.open.last_mut() {
            scope.push(name);
        }
        true
    }

    fn in_this_scope(&self, name: &str) -> bool {
        self.names
            .get(name)
            .and_then(|meanings| meanings.last())
            .is_some_and(|(depth, _)| *depth == self.open.len())
    }

    fn get(&self, name: &str) -> Option<&T> {
        Some(&self.names.get(name)?.last()?.1)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut T> {
        Some(&mut self.names.get_mut(name)?.last_mut()?.1)
    }
}

/// The four kinds of interface blocks. Each has its own names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Uniform,
    ShaderStorage,
    ShaderIn,
    ShaderOut,
}

#[doc(alias = "symbol_table_entry")]
#[derive(Debug)]
struct Symbol<V, F> {
    variable: Option<V>,
    function: Option<F>,
    ty: Option<Type>,
    blocks: [Option<Type>; 4],
}

impl<V, F> Default for Symbol<V, F> {
    fn default() -> Self {
        Self {
            variable: None,
            function: None,
            ty: None,
            blocks: [None; 4],
        }
    }
}

/// The variables, functions, types and interface blocks that a shader can see. `V` and `F` stand
/// for variables and functions.
#[doc(alias = "glsl_symbol_table")]
#[derive(Debug)]
pub struct SymbolTable<V, F> {
    symbols: Scopes<Symbol<V, F>>,
    precisions: Scopes<Precision>,
    /// In GLSL 1.10 a function and a variable can have the same name.
    pub separate_function_namespace: bool,
}

impl<V, F> Default for SymbolTable<V, F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, F> SymbolTable<V, F> {
    pub fn new() -> Self {
        Self {
            symbols: Scopes::new(),
            precisions: Scopes::new(),
            separate_function_namespace: false,
        }
    }

    /// The symbols in front of the first line of a parsed shader: the types of its version and
    /// extensions, and the default precisions of OpenGL ES.
    pub fn with_builtins(state: &State) -> Self {
        let mut table = Self::new();
        if state.es_shader {
            if state.stage == Stage::Fragment {
                table.set_default_precision("int", Precision::Medium);
            } else {
                table.set_default_precision("float", Precision::High);
                table.set_default_precision("int", Precision::High);
            }
            table.set_default_precision("sampler2D", Precision::Low);
            table.set_default_precision("samplerExternalOES", Precision::Low);
            table.set_default_precision("samplerCube", Precision::Low);
            table.set_default_precision("atomic_uint", Precision::High);
        }
        table.add_builtin_types(state);
        table
    }

    pub fn push_scope(&mut self) {
        self.symbols.push();
        self.precisions.push();
    }

    pub fn pop_scope(&mut self) {
        self.symbols.pop();
        self.precisions.pop();
    }

    pub fn name_declared_this_scope(&self, name: &str) -> bool {
        self.symbols.in_this_scope(name)
    }

    /// Returns `false` if the name is taken in this scope.
    pub fn add_variable(&mut self, name: &'static str, variable: V) -> bool
    where
        F: Clone,
    {
        let mut function = None;
        if self.separate_function_namespace {
            let in_this_scope = self.name_declared_this_scope(name);
            if let Some(existing) = self.symbols.get_mut(name) {
                if in_this_scope {
                    let free = existing.variable.is_none() && existing.ty.is_none();
                    if free {
                        existing.variable = Some(variable);
                    }
                    return free;
                }
                // The variable must not hide a function of an outer scope.
                function = existing.function.clone();
            }
        }
        self.symbols.add(
            name,
            Symbol {
                variable: Some(variable),
                function,
                ..Symbol::default()
            },
        )
    }

    /// Returns `false` if the name is taken in this scope.
    pub fn add_function(&mut self, name: &'static str, function: F) -> bool {
        if self.separate_function_namespace
            && self.name_declared_this_scope(name)
            && let Some(existing) = self.symbols.get_mut(name)
            && existing.function.is_none()
            && existing.ty.is_none()
        {
            existing.function = Some(function);
            return true;
        }
        self.symbols.add(
            name,
            Symbol {
                function: Some(function),
                ..Symbol::default()
            },
        )
    }

    /// Returns `false` if the name is taken in this scope.
    pub fn add_type(&mut self, name: &'static str, ty: Type) -> bool {
        self.symbols.add(
            name,
            Symbol {
                ty: Some(ty),
                ..Symbol::default()
            },
        )
    }

    /// Returns `false` if there is a block of this kind with the name.
    #[doc(alias = "add_interface")]
    pub fn add_block(&mut self, name: &'static str, block: Type, kind: BlockKind) -> bool {
        if let Some(existing) = self.symbols.get_mut(name) {
            let slot = &mut existing.blocks[kind as usize];
            let free = slot.is_none();
            if free {
                *slot = Some(block);
            }
            return free;
        }
        let mut symbol = Symbol::default();
        symbol.blocks[kind as usize] = Some(block);
        self.symbols.add(name, symbol)
    }

    pub fn variable(&self, name: &str) -> Option<&V> {
        self.symbols.get(name)?.variable.as_ref()
    }

    pub fn function(&self, name: &str) -> Option<&F> {
        self.symbols.get(name)?.function.as_ref()
    }

    pub fn ty(&self, name: &str) -> Option<Type> {
        self.symbols.get(name)?.ty
    }

    #[doc(alias = "get_interface")]
    pub fn block(&self, name: &str, kind: BlockKind) -> Option<Type> {
        self.symbols.get(name)?.blocks[kind as usize]
    }

    /// Makes [`variable`](Self::variable) return nothing for the name.
    pub fn disable_variable(&mut self, name: &str) {
        if let Some(symbol) = self.symbols.get_mut(name) {
            symbol.variable = None;
        }
    }

    pub fn replace_variable(&mut self, name: &str, variable: V) {
        if let Some(symbol) = self.symbols.get_mut(name) {
            symbol.variable = Some(variable);
        }
    }

    /// Sets the precision for declarations without one. It lasts until the end of the scope in
    /// which the type first got a default.
    #[doc(alias = "add_default_precision_qualifier")]
    pub fn set_default_precision(&mut self, type_name: &'static str, precision: Precision) {
        match self.precisions.get_mut(type_name) {
            Some(default) => *default = precision,
            None => {
                self.precisions.add(type_name, precision);
            }
        }
    }

    #[doc(alias = "get_default_precision_qualifier")]
    pub fn default_precision(&self, type_name: &str) -> Precision {
        self.precisions.get(type_name).copied().unwrap_or_default()
    }

    /// Adds the types that a shader with this version and these extensions knows.
    #[doc(alias = "_mesa_glsl_initialize_types")]
    pub fn add_builtin_types(&mut self, state: &State) {
        let versions = VERSIONS
            .iter()
            .filter(|(desktop, es, _)| state.is_version(*desktop, *es))
            .map(|(_, _, types)| *types);
        let deprecated = (state.compat_shader || state.has(Extension::ARB_compatibility))
            .then_some(DEPRECATED_STRUCTS);
        let extensions = EXTENSIONS
            .iter()
            .filter(|(extensions, _)| extensions.iter().any(|e| state.has(*e)))
            .map(|(_, types)| *types);
        for ty in versions.chain(deprecated).chain(extensions).flatten() {
            self.add_type(ty.name(), *ty);
        }
    }
}

/// Types with the first version of OpenGL and of OpenGL ES that has them. 0 stands for never.
#[doc(alias = "builtin_type_versions")]
const VERSIONS: &[(u32, u32, &[Type])] = &[
    (
        110,
        100,
        &[
            Type::VOID,
            Type::BOOL,
            Type::BVEC2,
            Type::BVEC3,
            Type::BVEC4,
            Type::INT,
            Type::IVEC2,
            Type::IVEC3,
            Type::IVEC4,
            Type::FLOAT,
            Type::VEC2,
            Type::VEC3,
            Type::VEC4,
            Type::MAT2,
            Type::MAT3,
            Type::MAT4,
            Type::SAMPLER2D,
            Type::SAMPLERCUBE,
            Type::GL_DEPTHRANGEPARAMETERS,
        ],
    ),
    (110, 300, &[Type::SAMPLER3D, Type::SAMPLER2DSHADOW]),
    (110, 0, &[Type::SAMPLER1D, Type::SAMPLER1DSHADOW]),
    (
        120,
        300,
        &[
            Type::MAT2X3,
            Type::MAT2X4,
            Type::MAT3X2,
            Type::MAT3X4,
            Type::MAT4X2,
            Type::MAT4X3,
        ],
    ),
    (
        130,
        300,
        &[
            Type::UINT,
            Type::UVEC2,
            Type::UVEC3,
            Type::UVEC4,
            Type::SAMPLER2DARRAY,
            Type::ISAMPLER2D,
            Type::ISAMPLER3D,
            Type::ISAMPLERCUBE,
            Type::ISAMPLER2DARRAY,
            Type::USAMPLER2D,
            Type::USAMPLER3D,
            Type::USAMPLERCUBE,
            Type::USAMPLER2DARRAY,
            Type::SAMPLERCUBESHADOW,
            Type::SAMPLER2DARRAYSHADOW,
        ],
    ),
    (
        130,
        0,
        &[
            Type::SAMPLER1DARRAY,
            Type::ISAMPLER1D,
            Type::ISAMPLER1DARRAY,
            Type::USAMPLER1D,
            Type::USAMPLER1DARRAY,
            Type::SAMPLER1DARRAYSHADOW,
        ],
    ),
    (
        140,
        320,
        &[
            Type::SAMPLERBUFFER,
            Type::ISAMPLERBUFFER,
            Type::USAMPLERBUFFER,
        ],
    ),
    (
        140,
        0,
        &[
            Type::SAMPLER2DRECT,
            Type::ISAMPLER2DRECT,
            Type::USAMPLER2DRECT,
            Type::SAMPLER2DRECTSHADOW,
        ],
    ),
    (150, 310, MULTISAMPLE),
    (150, 320, MULTISAMPLE_ARRAYS),
    (400, 320, CUBE_ARRAYS),
    (400, 0, DOUBLES),
    (420, 310, &[Type::ATOMIC_UINT]),
    (420, 310, ES31_IMAGES),
    (420, 320, IMAGE_BUFFERS),
    (420, 320, IMAGE_CUBE_ARRAYS),
    (420, 0, DESKTOP_IMAGES),
];

/// Structures of the built-in uniforms of the compatibility profile.
#[doc(alias = "deprecated_types")]
const DEPRECATED_STRUCTS: &[Type] = &[
    Type::GL_POINTPARAMETERS,
    Type::GL_MATERIALPARAMETERS,
    Type::GL_LIGHTSOURCEPARAMETERS,
    Type::GL_LIGHTMODELPARAMETERS,
    Type::GL_LIGHTMODELPRODUCTS,
    Type::GL_LIGHTPRODUCTS,
    Type::GL_FOGPARAMETERS,
];

/// Types that one of the extensions in front of them adds.
const EXTENSIONS: &[(&[Extension], &[Type])] = &[
    (
        &[
            Extension::ARB_texture_cube_map_array,
            Extension::EXT_texture_cube_map_array,
            Extension::OES_texture_cube_map_array,
        ],
        CUBE_ARRAYS,
    ),
    (&[Extension::ARB_texture_multisample], MULTISAMPLE),
    (
        &[
            Extension::ARB_texture_multisample,
            Extension::OES_texture_storage_multisample_2d_array,
        ],
        MULTISAMPLE_ARRAYS,
    ),
    (
        &[Extension::ARB_texture_rectangle],
        &[Type::SAMPLER2DRECT, Type::SAMPLER2DRECTSHADOW],
    ),
    (
        &[Extension::EXT_texture_array],
        &[
            Type::SAMPLER1DARRAY,
            Type::SAMPLER2DARRAY,
            Type::SAMPLER1DARRAYSHADOW,
            Type::SAMPLER2DARRAYSHADOW,
        ],
    ),
    (
        &[
            Extension::OES_EGL_image_external,
            Extension::OES_EGL_image_external_essl3,
        ],
        &[Type::SAMPLEREXTERNALOES],
    ),
    (&[Extension::OES_texture_3D], &[Type::SAMPLER3D]),
    (
        &[
            Extension::ARB_shader_image_load_store,
            Extension::EXT_texture_cube_map_array,
            Extension::OES_texture_cube_map_array,
        ],
        IMAGE_CUBE_ARRAYS,
    ),
    (&[Extension::ARB_shader_image_load_store], ES31_IMAGES),
    (&[Extension::ARB_shader_image_load_store], DESKTOP_IMAGES),
    (
        &[
            Extension::ARB_shader_image_load_store,
            Extension::EXT_texture_buffer,
            Extension::OES_texture_buffer,
        ],
        IMAGE_BUFFERS,
    ),
    (
        &[Extension::EXT_texture_buffer, Extension::OES_texture_buffer],
        &[
            Type::SAMPLERBUFFER,
            Type::ISAMPLERBUFFER,
            Type::USAMPLERBUFFER,
        ],
    ),
    (
        &[Extension::ARB_shader_atomic_counters],
        &[Type::ATOMIC_UINT],
    ),
    (&[Extension::ARB_gpu_shader_fp64], DOUBLES),
    (
        &[
            Extension::ARB_gpu_shader_int64,
            Extension::AMD_gpu_shader_int64,
        ],
        &[
            Type::INT64_T,
            Type::I64VEC2,
            Type::I64VEC3,
            Type::I64VEC4,
            Type::UINT64_T,
            Type::U64VEC2,
            Type::U64VEC3,
            Type::U64VEC4,
        ],
    ),
];

const CUBE_ARRAYS: &[Type] = &[
    Type::SAMPLERCUBEARRAY,
    Type::SAMPLERCUBEARRAYSHADOW,
    Type::ISAMPLERCUBEARRAY,
    Type::USAMPLERCUBEARRAY,
];

const MULTISAMPLE: &[Type] = &[Type::SAMPLER2DMS, Type::ISAMPLER2DMS, Type::USAMPLER2DMS];

const MULTISAMPLE_ARRAYS: &[Type] = &[
    Type::SAMPLER2DMSARRAY,
    Type::ISAMPLER2DMSARRAY,
    Type::USAMPLER2DMSARRAY,
];

const DOUBLES: &[Type] = &[
    Type::DOUBLE,
    Type::DVEC2,
    Type::DVEC3,
    Type::DVEC4,
    Type::DMAT2,
    Type::DMAT3,
    Type::DMAT4,
    Type::DMAT2X3,
    Type::DMAT2X4,
    Type::DMAT3X2,
    Type::DMAT3X4,
    Type::DMAT4X2,
    Type::DMAT4X3,
];

const ES31_IMAGES: &[Type] = &[
    Type::IMAGE2D,
    Type::IMAGE3D,
    Type::IMAGECUBE,
    Type::IMAGE2DARRAY,
    Type::IIMAGE2D,
    Type::IIMAGE3D,
    Type::IIMAGECUBE,
    Type::IIMAGE2DARRAY,
    Type::UIMAGE2D,
    Type::UIMAGE3D,
    Type::UIMAGECUBE,
    Type::UIMAGE2DARRAY,
];

const IMAGE_BUFFERS: &[Type] = &[Type::IMAGEBUFFER, Type::IIMAGEBUFFER, Type::UIMAGEBUFFER];

const IMAGE_CUBE_ARRAYS: &[Type] = &[
    Type::IMAGECUBEARRAY,
    Type::IIMAGECUBEARRAY,
    Type::UIMAGECUBEARRAY,
];

const DESKTOP_IMAGES: &[Type] = &[
    Type::IMAGE1D,
    Type::IMAGE2DRECT,
    Type::IMAGE1DARRAY,
    Type::IMAGE2DMS,
    Type::IMAGE2DMSARRAY,
    Type::IIMAGE1D,
    Type::IIMAGE2DRECT,
    Type::IIMAGE1DARRAY,
    Type::IIMAGE2DMS,
    Type::IIMAGE2DMSARRAY,
    Type::UIMAGE1D,
    Type::UIMAGE2DRECT,
    Type::UIMAGE1DARRAY,
    Type::UIMAGE2DMS,
    Type::UIMAGE2DMSARRAY,
];

#[cfg(test)]
mod tests {
    use super::*;

    type Table = SymbolTable<u32, char>;

    #[test]
    fn scopes_hide_names() {
        let mut table = Table::new();
        assert!(table.add_variable("a", 1));
        assert!(!table.add_function("a", 'f'));
        table.push_scope();
        assert!(!table.name_declared_this_scope("a"));
        assert!(table.add_type("a", Type::VEC4));
        assert_eq!(
            (table.variable("a"), table.ty("a")),
            (None, Some(Type::VEC4))
        );
        table.pop_scope();
        assert_eq!((table.variable("a"), table.ty("a")), (Some(&1), None));
    }

    #[test]
    fn functions_have_their_own_names_in_the_first_version() {
        let mut table = Table::new();
        table.separate_function_namespace = true;
        assert!(table.add_function("a", 'f') && table.add_variable("a", 1));
        assert!(!table.add_variable("a", 2));
        table.push_scope();
        assert!(table.add_variable("a", 3));
        assert_eq!(
            (table.variable("a"), table.function("a")),
            (Some(&3), Some(&'f'))
        );
    }

    #[test]
    fn precision_stays_where_it_was_set_first() {
        let mut table = Table::new();
        table.set_default_precision("int", Precision::High);
        table.push_scope();
        table.set_default_precision("int", Precision::Low);
        table.set_default_precision("float", Precision::Low);
        table.pop_scope();
        assert_eq!(table.default_precision("int"), Precision::Low);
        assert_eq!(table.default_precision("float"), Precision::None);
    }

    #[test]
    fn types_depend_on_version_and_extensions() {
        let mut state = State::new(Stage::Fragment);
        let table = Table::with_builtins(&state);
        assert!(table.ty("sampler2DRect").is_some() && table.ty("gl_FogParameters").is_some());
        assert!(table.ty("uint").is_none() && table.ty("image2D").is_none());

        state.es_shader = true;
        state.compat_shader = false;
        state.language_version = 310;
        state.extensions = Default::default();
        state
            .extensions
            .set(Extension::EXT_texture_buffer, true, false);
        let table = Table::with_builtins(&state);
        assert!(table.ty("image2D").is_some() && table.ty("uimageBuffer").is_some());
        assert!(table.ty("image1D").is_none() && table.ty("gl_FogParameters").is_none());
        assert_eq!(table.default_precision("int"), Precision::Medium);
    }
}
