// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Elements of arrays and members of structures.

use uam_ast::Extension::*;
use uam_ast::{Expr, Loc};
use uam_ir::{List, Rvalue, VarMode};
use uam_types::{Stage, context};

use crate::Hir;

impl Hir<'_> {
    /// Remembers the size of the built-in arrays that a shader gives a size to.
    #[doc(alias = "check_builtin_array_max_size")]
    pub(crate) fn check_builtin_array_size(&mut self, name: &str, size: u32, loc: Loc) {
        let planes = context::MAX_CLIP_PLANES;
        match name {
            "gl_TexCoord" if size > context::MAX_TEXTURE_COORD_UNITS => self.error(
                loc,
                format_args!(
                    "`gl_TexCoord' array size cannot be larger than gl_MaxTextureCoords ({})",
                    context::MAX_TEXTURE_COORD_UNITS
                ),
            ),
            "gl_ClipDistance" => {
                self.state.clip_dist_size = size;
                if size.wrapping_add(self.state.cull_dist_size) > planes {
                    self.error(
                        loc,
                        format_args!(
                            "`gl_ClipDistance' array size cannot be larger than \
                             gl_MaxClipDistances ({planes})"
                        ),
                    );
                }
            }
            "gl_CullDistance" => {
                self.state.cull_dist_size = size;
                if size.wrapping_add(self.state.clip_dist_size) > planes {
                    self.error(
                        loc,
                        format_args!(
                            "`gl_CullDistance' array size cannot be larger than \
                             gl_MaxCullDistances ({planes})"
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    fn update_max_array_access(&mut self, array: &Rvalue, index: i32, loc: Loc) {
        let size = index.wrapping_add(1) as u32;
        match array {
            Rvalue::Var(d) => {
                let var = &mut self.ir[d.var];
                if index > var.data.max_array_access {
                    var.data.max_array_access = index;
                    let name = var.name();
                    self.check_builtin_array_size(name, size, loc);
                }
            }
            Rvalue::Field(f) => {
                let mut block = &*f.record;
                while let Rvalue::Index(i) = block {
                    block = &i.array;
                }
                let Some(var) = block.as_var() else { return };
                let var = &mut self.ir[var];
                if !var.is_interface_instance() {
                    return;
                }
                let access = var
                    .max_ifc_array_access
                    .as_mut()
                    .and_then(|all| all.get_mut(f.field));
                if let Some(access) = access
                    && index > *access
                {
                    *access = index;
                    let name = f.record.ty().members()[f.field].name;
                    self.check_builtin_array_size(name, size, loc);
                }
            }
            _ => {}
        }
    }

    fn check_constant_index(&mut self, array: &Rvalue, index: i32, loc: Loc) {
        let ty = array.ty();
        let (name, size) = if ty.is_matrix() {
            ("matrix", ty.matrix_columns.into())
        } else if ty.is_vector() {
            ("vector", ty.vector_elements.into())
        } else {
            ("array", ty.array_size())
        };
        if size > 0 && size <= index {
            self.error(loc, format_args!("{name} index must be < {size}"));
        } else if index < 0 {
            self.error(loc, "error index must be >= 0");
        }
        if ty.is_array() {
            self.update_max_array_access(array, index, loc);
        }
    }

    fn check_dynamic_index(&mut self, array: &Rvalue, loc: Loc) {
        let ty = array.ty();
        let state = &mut *self.state;
        let Some(var) = array.variable_referenced() else {
            return;
        };
        let mode = self.ir[var].data.mode;
        let patch = self.ir[var].data.patch;
        let has_gpu_shader5 =
            state.has(ARB_gpu_shader5) || state.has(EXT_gpu_shader5) || state.has(OES_gpu_shader5);
        if ty.is_unsized_array() {
            let has_implicit_size = mode == VarMode::ShaderIn
                && (state.stage == Stage::TessCtrl || state.stage == Stage::TessEval && !patch);
            if has_implicit_size {
                if array.whole_variable().is_some() {
                    self.ir[var].data.max_array_access = context::MAX_PATCH_VERTICES as i32 - 1;
                }
            } else if state.stage == Stage::TessCtrl && mode == VarMode::ShaderOut && !patch {
                // The layout gives the size later.
            } else if mode != VarMode::ShaderStorage {
                state.error(loc, "unsized array index must be constant");
            } else if let Some(block) = self.ir[var].interface_type()
                && let Some(field) = block.field_index(self.ir[var].name())
                && field + 1 != block.length as usize
            {
                state.error(
                    loc,
                    "Indirect access on unsized array is limited to the last member of SSBO.",
                );
            }
        } else if ty.without_array().is_interface()
            && mode == VarMode::Uniform
            && !state.is_version(400, 320)
            && !has_gpu_shader5
        {
            state.error(loc, "uniform block array index must be constant");
        } else if ty.without_array().is_interface()
            && mode == VarMode::ShaderStorage
            && !state.is_version(400, 0)
            && !state.has(ARB_gpu_shader5)
        {
            state.error(loc, "shader storage block array index must be constant");
        } else if array.whole_variable().is_some() {
            self.ir[var].data.max_array_access = ty.array_size() - 1;
        }

        if ty.without_array().is_sampler()
            && !state.is_version(400, 320)
            && !has_gpu_shader5
            && !state.has_bindless()
        {
            let problem = "sampler arrays indexed with non-constant expressions";
            if state.is_version(130, 300) {
                let version = if state.es_shader { "ES 3.00" } else { "1.30" };
                state.error(
                    loc,
                    format_args!("{problem} are forbidden in GLSL {version} and later"),
                );
            } else {
                let version = if state.es_shader { "3.00" } else { "1.30" };
                state.warning(
                    loc,
                    format_args!("{problem} will be forbidden in GLSL {version} and later"),
                );
            }
        }
        if state.es_shader && ty.without_array().is_image() {
            state.error(
                loc,
                "image arrays indexed with non-constant expressions are forbidden in GLSL ES.",
            );
        }
    }

    #[doc(alias = "_mesa_ast_array_index_to_hir")]
    pub(crate) fn index(
        &mut self,
        array: Rvalue,
        index: Rvalue,
        loc: Loc,
        index_loc: Loc,
    ) -> Rvalue {
        let ty = array.ty();
        let has_elements = ty.is_array() || ty.is_matrix() || ty.is_vector();
        if !ty.is_error() && !has_elements {
            self.error(
                index_loc,
                "cannot dereference non-array / non-matrix / non-vector",
            );
        }
        let index_ty = index.ty();
        if !index_ty.is_error() {
            if !index_ty.is_integer() {
                self.error(index_loc, "array index must be integer type");
            } else if !index_ty.is_scalar() {
                self.error(index_loc, "array index must be scalar");
            }
        }
        match index.evaluate(&self.ir) {
            Some(value) if index_ty.is_integer() => {
                self.check_constant_index(&array, value.i32(0), loc);
            }
            None if ty.is_array() => self.check_dynamic_index(&array, loc),
            _ => {}
        }
        if ty.is_error() {
            return array;
        }
        Rvalue::index(array, index)
    }

    #[doc(alias = "_mesa_ast_field_selection_to_hir")]
    pub(crate) fn field(&mut self, to: List, e: &Expr, of: &Expr, name: &str) -> Rvalue {
        let value = self.expr(to, of);
        let ty = value.ty();
        if ty.is_error() {
            return Rvalue::Error;
        }
        if ty.is_record() || ty.is_interface() {
            if ty.field_index(name).is_some() {
                return Rvalue::field(value, name);
            }
            self.error(
                e.loc,
                format_args!("cannot access field `{name}' of structure"),
            );
        } else if ty.is_vector() || self.state.has_420pack() && ty.is_scalar() {
            let swizzle = Rvalue::named_swizzle(value, name, ty.vector_elements.into());
            if let Some(swizzle) = swizzle {
                return swizzle;
            }
            self.error(e.loc, format_args!("invalid swizzle / mask `{name}'"));
        } else {
            self.error(
                e.loc,
                format_args!("cannot access field `{name}' of non-structure / non-vector"),
            );
        }
        Rvalue::Error
    }

    /// Remembers that all elements of an array are used.
    pub(crate) fn mark_whole_array_access(&mut self, value: &Rvalue) {
        if let Rvalue::Var(d) = value {
            self.ir[d.var].data.max_array_access = (d.ty.length as i32).wrapping_sub(1);
        }
    }
}
