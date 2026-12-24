// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Makes the intermediate representation of a shader out of its syntax tree.
//!
//! [`ast_to_hir`] checks the shader and translates it, [`lower_subroutine`] resolves the calls
//! through subroutine uniforms behind that. [`compile`] does both.
//!
//! The functions call themselves for each level of the syntax tree. The parser limits the depth
//! of the tree, for the deepest ones the thread needs a stack of 32 MiB, or 64 MiB in a debug
//! build.

mod block;
mod builtin;
mod call;
mod check;
mod constructor;
mod convert;
mod declaration;
mod expr;
mod function;
mod index;
mod layout;
mod overload;
mod qualifier;
mod statement;
mod subroutine;
mod variables;

use std::fmt::Display;

use uam_ast::{Loc, Loop, State, SymbolTable};
use uam_ir::{FuncId, Inst, Ir, Shader, SigId, VarId, VarMode};

pub use builtin::Builtins;
use statement::SwitchState;
pub use subroutine::lower_subroutine;

/// Everything that is known on the way through the syntax tree.
struct Hir<'a> {
    state: &'a mut State,
    ir: Ir,
    symbols: SymbolTable<VarId, FuncId>,
    builtins: Builtins,
    /// Whether the shader asked for a function that it does not declare itself.
    uses_builtin_functions: bool,
    current_function: Option<SigId>,
    /// Whether there is a `return` in the current function.
    found_return: bool,
    #[doc(alias = "loop_nesting_ast")]
    innermost_loop: Option<&'a Loop>,
    switch: Option<SwitchState>,
    /// Whether the innermost thing that `break` leaves is a `switch`.
    is_switch_innermost: bool,
    /// Functions that a subroutine uniform can stand for.
    subroutines: Vec<FuncId>,
    /// Prototypes that declare a type of subroutines.
    subroutine_types: Vec<FuncId>,
}

impl Hir<'_> {
    fn error(&mut self, loc: Loc, message: impl Display) {
        self.state.error(loc, message);
    }

    fn warning(&mut self, loc: Loc, message: impl Display) {
        self.state.warning(loc, message);
    }

    /// Checks the whole shader and puts the declarations of variables to the front.
    fn finish(&mut self) {
        self.check_subroutines();
        self.check_recursion();
        self.check_outputs();
        for node in self.ir.nodes(self.ir.body) {
            if matches!(self.ir[node], Inst::Variable(_)) {
                self.ir.remove(node);
                self.ir.push_head(self.ir.body, node);
            }
        }
        if let Some(&var) = self.symbols.variable("gl_FragCoord") {
            self.state.fs_uses_gl_fragcoord = self.ir[var].data.used;
        }
        self.remove_per_vertex_blocks(VarMode::ShaderIn);
        self.remove_per_vertex_blocks(VarMode::ShaderOut);
        self.check_write_only_reads();
    }
}

/// Translates a shader. Returns nothing if there is an error, then the messages are in `state`.
///
/// The second result is what [`lower_subroutine`] needs: all functions that a subroutine uniform
/// can stand for.
#[doc(alias = "_mesa_ast_to_hir")]
pub fn ast_to_hir(state: &mut State) -> Option<(Shader, Vec<FuncId>)> {
    if state.error {
        return None;
    }
    let nodes = std::mem::take(&mut state.translation_unit);
    let mut hir = Hir {
        symbols: SymbolTable::with_builtins(state),
        state,
        ir: Ir::default(),
        builtins: Builtins::default(),
        uses_builtin_functions: false,
        current_function: None,
        found_return: false,
        innermost_loop: None,
        switch: None,
        is_switch_innermost: false,
        subroutines: Vec::new(),
        subroutine_types: Vec::new(),
    };
    if !nodes.is_empty() {
        hir.add_builtin_variables();
        hir.symbols.separate_function_namespace = hir.state.language_version == 110;
        hir.state.gs_input_prim_type_specified = false;
        hir.state.tcs_output_vertices_specified = false;
        hir.state.cs_input_local_size_specified = false;
        hir.symbols.push_scope();
        for node in &nodes {
            hir.node(hir.ir.body, node);
        }
        hir.finish();
    }
    if hir.state.error {
        return None;
    }
    let mut shader = hir.shader();
    if hir.state.error {
        return None;
    }
    subroutine::assign_subroutine_indexes(&mut hir.ir, &hir.subroutines);
    shader.ir = hir.ir;
    Some((shader, hir.subroutines))
}

/// Makes the shader that the optimizer takes. Returns nothing if there is an error, then the
/// messages are in `state`.
#[doc(alias = "_mesa_glsl_compile_shader")]
pub fn compile(state: &mut State) -> Option<Shader> {
    let (mut shader, subroutines) = ast_to_hir(state)?;
    lower_subroutine(&mut shader.ir, &subroutines, state);
    if state.error {
        return None;
    }
    shader.info_log.clone_from(&state.info_log);
    Some(shader)
}
