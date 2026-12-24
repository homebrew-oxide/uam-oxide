// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Calls of functions, methods and subroutines.

use uam_ast::{Callee, Expr, ExprKind, Loc, Op as AstOp};
use uam_ir::build::{Emitter, binop, unop};
use uam_ir::{
    Assign, Call, Deref, FuncId, Inst, List, Op, Rvalue, SigId, VarId, VarMode, generate_inline,
};
use uam_types::{Stage, Type};

use crate::Hir;
use crate::convert::convert_component;
use crate::expr::set_is_lhs;

/// A call of a subroutine uniform: the variable, and the element if it is an array.
type Subroutine = (VarId, Option<Rvalue>);

/// What the name of a function looks like with its arguments.
#[doc(alias = "prototype_string")]
pub(crate) fn prototype(
    result: Option<Type>,
    name: &str,
    types: impl Iterator<Item = Type>,
) -> String {
    let result = result.map_or(String::new(), |ty| format!("{} ", ty.name));
    let types: Vec<_> = types.map(|ty| ty.name).collect();
    format!("{result}{name}({})", types.join(", "))
}

fn is_atomic_function(name: &str) -> bool {
    matches!(
        name,
        "atomicAdd"
            | "atomicMin"
            | "atomicMax"
            | "atomicAnd"
            | "atomicOr"
            | "atomicXor"
            | "atomicExchange"
            | "atomicCompSwap"
    )
}

/// The input of the shader that a value is a part of.
fn shader_input(mut value: &Rvalue, allow_members: bool) -> Option<VarId> {
    loop {
        value = match value {
            Rvalue::Index(i) => &i.array,
            Rvalue::Field(f) if allow_members => &f.record,
            _ => return value.as_var(),
        }
    }
}

impl Hir<'_> {
    #[doc(alias = "ast_function_expression")]
    pub(crate) fn call(&mut self, to: List, e: &Expr, callee: &Callee, args: &[Expr]) -> Rvalue {
        let callee = match callee {
            Callee::Type(specifier) => return self.constructor(to, specifier, args),
            Callee::Expr(callee) => callee,
        };
        if let ExprKind::Field(of, name) = &callee.kind {
            return self.method(to, e.loc, of, name, args);
        }
        let mut values = self.arguments(to, args);
        let (name, element) = match &callee.kind {
            ExprKind::Identifier(name) => (*name, None),
            ExprKind::Op(AstOp::ArrayIndex, operands) => {
                match self.subroutine_element(to, e.loc, operands, &values) {
                    Some((name, element)) => (name, Some(element)),
                    None => return Rvalue::Error,
                }
            }
            _ => {
                self.error(e.loc, "function name is not an identifier");
                return Rvalue::Error;
            }
        };
        let mut subroutine = None;
        let sig = self.match_function(name, &values).or_else(|| {
            let (var, sig) = self.match_subroutine(name, &values)?;
            subroutine = Some(var);
            sig
        });
        let Some(sig) = sig else {
            self.no_matching_function(name, e.loc, &values);
            return Rvalue::Error;
        };
        if !self.verify_arguments(sig, &values, args) {
            return Rvalue::Error;
        }
        let is_builtin = self.ir[sig].is_builtin;
        if is_builtin && name == "ftransform" {
            let matrix = self.symbols.variable("gl_ModelViewProjectionMatrix");
            let vertex = self.symbols.variable("gl_Vertex");
            let (Some(&matrix), Some(&vertex)) = (matrix, vertex) else {
                return Rvalue::Error;
            };
            return binop(Op::Mul, self.ir.deref(matrix), self.ir.deref(vertex));
        }
        if self.state.stage == Stage::TessCtrl && is_builtin && name == "barrier" {
            self.check_barrier(to, e.loc);
        }
        let subroutine = subroutine.map(|var| (var, element));
        self.generate_call(to, sig, &mut values, subroutine)
            .unwrap_or_else(|| Emitter::end(&mut self.ir, to).temp(Type::VOID).into())
    }

    fn check_barrier(&mut self, to: List, loc: Loc) {
        let is_in_main = self
            .current_function
            .is_some_and(|sig| self.ir.function_name(sig) == "main");
        if !is_in_main {
            self.error(loc, "barrier() may only be used in main()");
        }
        if self.found_return {
            self.error(loc, "barrier() may not be used after return");
        }
        if self.current_function.map(|sig| self.ir[sig].body) != Some(to) {
            self.error(loc, "barrier() may not be used in control flow");
        }
    }

    #[doc(alias = "handle_method")]
    fn method(&mut self, to: List, loc: Loc, of: &Expr, name: &str, args: &[Expr]) -> Rvalue {
        self.state
            .check_version(120, 300, loc, "methods not supported");
        set_is_lhs(of);
        let value = self.expr(to, of);
        let ty = value.ty();
        if name != "length" {
            self.error(loc, format_args!("unknown method: `{name}'"));
            return Rvalue::Error;
        }
        if !args.is_empty() {
            self.error(loc, "length method takes no arguments");
            return Rvalue::Error;
        }
        if ty.is_unsized_array() {
            if !self.state.has_shader_storage_buffer_objects() {
                self.error(
                    loc,
                    "length called on unsized array only available with \
                     ARB_shader_storage_buffer_object",
                );
            }
            return unop(Op::SsboUnsizedArrayLength, value);
        }
        if ty.is_array() {
            return ty.array_size().into();
        }
        if !ty.is_vector() && !ty.is_matrix() {
            self.error(loc, "length called on scalar.");
            return Rvalue::Error;
        }
        if !self.state.has_420pack() {
            self.error(
                loc,
                "length method on matrix only available with ARB_shading_language_420pack",
            );
            return Rvalue::Error;
        }
        let length = if ty.is_matrix() {
            ty.matrix_columns
        } else {
            ty.vector_elements
        };
        i32::from(length).into()
    }

    /// The name of the function and the element of the array of subroutine uniforms in front of
    /// the parentheses of a call.
    #[doc(alias = "generate_array_index")]
    fn subroutine_element(
        &mut self,
        to: List,
        loc: Loc,
        operands: &[Expr],
        args: &[Rvalue],
    ) -> Option<(&'static str, Rvalue)> {
        let [array, index] = operands else {
            return None;
        };
        if let ExprKind::Op(AstOp::ArrayIndex, operands) = &array.kind {
            let (name, outer) = self.subroutine_element(to, loc, operands, args)?;
            let value = self.expr(to, index);
            return Some((name, self.index(outer, value, loc, index.loc)));
        }
        let name = match array.kind {
            ExprKind::Identifier(name) | ExprKind::Field(_, name) => name,
            _ => "(null)",
        };
        let Some((var, Some(_))) = self.match_subroutine(name, args) else {
            self.error(loc, format_args!("Unknown subroutine `{name}'"));
            return None;
        };
        let value = self.expr(to, index);
        Some((name, Rvalue::index(self.ir.deref(var), value)))
    }

    /// The function that a shader calls with this name, either its own or a built-in one.
    #[doc(alias = "match_function_by_name")]
    fn match_function(&mut self, name: &'static str, args: &[Rvalue]) -> Option<SigId> {
        if self.symbols.ty(name).is_some()
            || !self.symbols.separate_function_namespace && self.symbols.variable(name).is_some()
        {
            return None;
        }
        let mut own = None;
        if let Some(&function) = self.symbols.function(name) {
            // In OpenGL ES the shader can only add signatures to a built-in function.
            let allow_builtins = self.state.es_shader || self.ir[function].signatures.is_empty();
            let (sig, is_exact) = self.matching_signature(function, args, allow_builtins);
            if is_exact || !allow_builtins {
                return sig;
            }
            own = sig;
        }
        self.uses_builtin_functions = true;
        let function = self.builtins.function(&mut self.ir, name);
        function
            .and_then(|function| self.matching_signature(function, args, true).0)
            .or(own)
    }

    /// The name that the uniform for a subroutine has in the symbol table.
    pub(crate) fn subroutine_uniform_name(&self, name: &str) -> String {
        let prefix = match self.state.stage {
            Stage::Vertex => "__subu_v",
            Stage::TessCtrl => "__subu_t",
            Stage::TessEval => "__subu_e",
            Stage::Geometry => "__subu_g",
            Stage::Fragment => "__subu_f",
            Stage::Compute => "__subu_c",
        };
        format!("{prefix}_{name}")
    }

    /// The subroutine uniform with this name, and the signature if the arguments fit.
    #[doc(alias = "match_subroutine_by_name")]
    fn match_subroutine(&self, name: &str, args: &[Rvalue]) -> Option<(VarId, Option<SigId>)> {
        let &var = self.symbols.variable(&self.subroutine_uniform_name(name))?;
        let ty = self.ir[var].ty.without_array();
        let function = self.subroutine_type(ty.name)?;
        Some((var, self.matching_signature(function, args, false).0))
    }

    /// The prototype that declares a type of subroutines.
    pub(crate) fn subroutine_type(&self, name: &str) -> Option<FuncId> {
        self.subroutine_types
            .iter()
            .copied()
            .find(|&function| self.ir[function].name == name)
    }

    #[doc(alias = "no_matching_function_error")]
    fn no_matching_function(&mut self, name: &'static str, loc: Loc, args: &[Rvalue]) {
        let own = self.symbols.function(name).copied();
        let builtin = if self.uses_builtin_functions {
            self.builtins.function(&mut self.ir, name)
        } else {
            None
        };
        if own.is_none() && builtin.is_none() {
            self.error(loc, format_args!("no function with name '{name}'"));
            return;
        }
        let call = prototype(None, name, args.iter().map(Rvalue::ty));
        self.error(
            loc,
            format_args!("no matching function for call to `{call}'; candidates are:"),
        );
        for function in [own, builtin].into_iter().flatten() {
            for sig in self.ir[function].signatures.clone() {
                if self.is_available(sig) {
                    let candidate = self.prototype(sig);
                    self.error(loc, format_args!("   {candidate}"));
                }
            }
        }
    }

    pub(crate) fn prototype(&self, sig: SigId) -> String {
        let types = self.ir[sig].parameters.iter().map(|&p| self.ir[p].ty);
        prototype(
            Some(self.ir[sig].return_type),
            self.ir.function_name(sig),
            types,
        )
    }

    /// Checks what the types of the arguments do not say.
    #[doc(alias = "verify_parameter_modes")]
    fn verify_arguments(&mut self, sig: SigId, values: &[Rvalue], args: &[Expr]) -> bool {
        let parameters = self.ir[sig].parameters.clone();
        for ((parameter, value), arg) in parameters.into_iter().zip(values).zip(args) {
            if !self.verify_argument(parameter, value, arg) {
                return false;
            }
        }
        if is_atomic_function(self.ir.function_name(sig))
            && let (Some(value), Some(arg)) = (values.first(), args.first())
        {
            let is_shared = value.variable_referenced().is_some_and(|var| {
                let var = &self.ir[var];
                var.is_in_shader_storage_block() || var.data.mode == VarMode::ShaderShared
            });
            if !is_shared {
                self.error(
                    arg.loc,
                    "First argument to atomic function must be a buffer or shared variable",
                );
                return false;
            }
        }
        true
    }

    fn verify_argument(&mut self, parameter: VarId, value: &Rvalue, arg: &Expr) -> bool {
        let formal = self.ir[parameter].data;
        let ty = self.ir[parameter].ty;
        let name = self.ir[parameter].name();
        let loc = arg.loc;
        if formal.mode == VarMode::ConstIn && value.as_constant().is_none() {
            self.error(
                loc,
                format_args!("parameter `in {name}' must be a constant expression"),
            );
            return false;
        }
        if formal.must_be_shader_input {
            let mut input = value;
            if let Rvalue::Swizzle(swizzle) = value {
                if !self.state.is_version(440, 0) {
                    self.error(loc, format_args!("parameter `{name}` must not be swizzled"));
                    return false;
                }
                input = &swizzle.value;
            }
            let var = shader_input(input, !self.state.es_shader)
                .filter(|&var| self.ir[var].data.mode == VarMode::ShaderIn);
            let Some(var) = var else {
                self.error(
                    loc,
                    format_args!("parameter `{name}` must be a shader input"),
                );
                return false;
            };
            self.ir[var].data.must_be_shader_input = true;
        }

        let var = value.variable_referenced();
        let mode = match formal.mode {
            VarMode::FunctionOut => Some("out"),
            VarMode::FunctionInout => Some("inout"),
            _ => None,
        };
        if let (Some(mode), Some(description)) = (mode, arg.non_lvalue_description.get()) {
            self.error(
                loc,
                format_args!("function parameter '{mode} {name}' references a {description}"),
            );
            return false;
        }
        if formal.mode != VarMode::FunctionOut
            && let Some(var) = var
        {
            let data = &self.ir[var].data;
            let var_name = self.ir[var].name();
            if matches!(data.mode, VarMode::Auto | VarMode::ShaderOut)
                && !data.assigned
                && !var_name.starts_with("gl_")
            {
                self.warning(loc, format_args!("`{var_name}' used uninitialized"));
            }
        }
        if let Some(mode) = mode {
            if let Some(var) = var {
                self.ir[var].data.assigned = true;
                if self.ir[var].data.read_only {
                    let var_name = self.ir[var].name();
                    self.error(
                        loc,
                        format_args!(
                            "function parameter '{mode} {name}' references the read-only \
                             variable '{var_name}'"
                        ),
                    );
                    return false;
                }
            }
            if !value.is_lvalue(&self.ir, self.state.has_bindless()) {
                self.error(
                    loc,
                    format_args!("function parameter '{mode} {name}' is not an lvalue"),
                );
                return false;
            }
        }
        if ty.is_image()
            && let Some(var) = var
        {
            let actual = self.ir[var].data;
            for (actual, formal, qualifier) in [
                (actual.memory_coherent, formal.memory_coherent, "coherent"),
                (actual.memory_volatile, formal.memory_volatile, "volatile"),
                (actual.memory_restrict, formal.memory_restrict, "restrict"),
                (actual.memory_read_only, formal.memory_read_only, "readonly"),
                (
                    actual.memory_write_only,
                    formal.memory_write_only,
                    "writeonly",
                ),
            ] {
                if actual && !formal {
                    self.error(
                        loc,
                        format_args!(
                            "function call parameter `{name}' drops `{qualifier}' qualifier"
                        ),
                    );
                    return false;
                }
            }
        }
        true
    }

    /// Adds a call and returns its result, or nothing if the function returns nothing.
    fn generate_call(
        &mut self,
        to: List,
        sig: SigId,
        args: &mut Vec<Rvalue>,
        subroutine: Option<Subroutine>,
    ) -> Option<Rvalue> {
        let behind = self.ir.new_list();
        for (i, arg) in args.iter_mut().enumerate() {
            let parameter = &self.ir[self.ir[sig].parameters[i]];
            let (ty, mode) = (parameter.ty, parameter.data.mode);
            if !ty.is_numeric() && !ty.is_boolean() {
                continue;
            }
            let value = std::mem::replace(arg, Rvalue::Error);
            *arg = match mode {
                VarMode::FunctionOut | VarMode::FunctionInout => {
                    self.fix_parameter(to, behind, value, ty, mode == VarMode::FunctionInout)
                }
                _ => convert_component(&self.ir, value, ty),
            };
        }
        if self.state.is_version(120, 100)
            && let Some(value) = self.ir.evaluate_call(sig, args)
        {
            return Some(value.into());
        }

        let ty = self.ir[sig].return_type;
        let result = (!ty.is_void()).then(|| Emitter::end(&mut self.ir, to).temp(ty));
        let mut call = Call {
            callee: sig,
            return_deref: result.map(Rvalue::from),
            args: std::mem::take(args),
            sub_var: subroutine,
        };
        if self.ir[sig].is_builtin {
            // The node is only a mark for the place.
            let node = self.ir.emit(to, Inst::Barrier);
            generate_inline(&mut self.ir, node, &mut call);
            self.ir.remove(node);
        } else {
            self.ir.emit(to, Inst::Call(call));
        }
        self.ir.append_list(to, behind);
        result.map(Rvalue::from)
    }

    /// Gives an argument that is written a temporary variable, if it is not a variable of the
    /// right type itself. `behind` gets what stores the result.
    fn fix_parameter(
        &mut self,
        to: List,
        behind: List,
        mut value: Rvalue,
        ty: Type,
        is_inout: bool,
    ) -> Rvalue {
        let is_variable = value.as_var().is_some();
        if is_variable && value.ty() == ty {
            return value;
        }
        let mut to = Emitter::end(&mut self.ir, to);
        if !is_variable {
            copy_indices_to_temps(&mut to, &mut value);
        }
        let temp = to.temp(ty);
        if is_inout {
            let old = to.ir.copy_value(&value);
            to.emit(Inst::Assign(Assign::new(temp, old, None)));
        }
        let result = convert_component(&self.ir, temp.into(), value.ty());
        self.ir
            .emit(behind, Inst::Assign(Assign::new(value, result, None)));
        temp.into()
    }
}

/// Reads the indices in something that is written, so that they are not read again after the
/// call.
#[doc(alias = "copy_index_derefs_to_temps")]
fn copy_indices_to_temps(to: &mut Emitter<'_>, value: &mut Rvalue) {
    if let Rvalue::Index(i) = value
        && let Some(var) = i.index.variable_referenced()
    {
        let data = &to.ir[var].data;
        if !data.read_only && !data.memory_read_only {
            let index = std::mem::replace(&mut *i.index, Rvalue::Error);
            let temp: Deref = to.temp(index.ty());
            to.emit(Inst::Assign(Assign::new(temp, index, None)));
            *i.index = temp.into();
        }
    }
    for operand in value.operands_mut() {
        copy_indices_to_temps(to, operand);
    }
}
