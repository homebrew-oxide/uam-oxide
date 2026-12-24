// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! Prototypes and definitions of functions.

use uam_ast::{Compound, Flags, Function, Loc, Parameter, Qualifier};
use uam_ir::{FuncId, Function as IrFunction, Inst, Rvalue, SigId, VarId, VarMode};
use uam_types::Type;

use crate::Hir;

const MAX_SUBROUTINES: u32 = 256;

/// Whether two declarations of a function can have parameters with these modes in the same place.
fn modes_match(a: VarMode, b: VarMode) -> bool {
    use VarMode::*;
    a == b || matches!((a, b), (ConstIn, FunctionIn) | (FunctionIn, ConstIn))
}

impl<'a> Hir<'a> {
    /// Gives nothing for `void` and for a parameter with an error.
    #[doc(alias = "ast_parameter_declarator")]
    fn parameter(
        &mut self,
        parameter: &Parameter,
        is_definition: bool,
        void: &mut Option<Loc>,
    ) -> Option<VarId> {
        let loc = parameter.loc;
        let name = parameter.identifier;
        let full = parameter.ty.as_ref()?;
        let (ty, type_name) = self.full_type(full);
        let ty = ty.unwrap_or_else(|| {
            let type_name = type_name.map_or(String::new(), |name| format!(" `{name}'"));
            let name = name.unwrap_or("(null)");
            self.error(
                loc,
                format_args!("invalid type{type_name} in declaration of `{name}'"),
            );
            Type::ERROR
        });
        if ty.is_void() {
            if name.is_some() {
                self.error(loc, "named parameter cannot have type `void'");
            }
            *void = Some(loc);
            return None;
        }
        if is_definition && name.is_none() {
            self.error(loc, "formal parameter lacks a name");
            return None;
        }
        let mut ty = self.array_type(loc, ty, parameter.array.as_deref());
        if ty.is_unsized_array() {
            self.error(loc, "arrays passed as parameters must have a declared size");
            ty = Type::ERROR;
        }
        let var = self
            .ir
            .new_var(ty, name.unwrap_or_default(), VarMode::FunctionIn);
        if name.is_none() {
            self.ir[var].given_name = None;
        }
        self.apply_type_qualifier(&full.qualifier, var, loc, true);
        if matches!(
            self.ir[var].data.mode,
            VarMode::FunctionInout | VarMode::FunctionOut
        ) {
            let has_bindless = self.state.has_bindless();
            if ty.contains_atomic() || !has_bindless && ty.contains_opaque() {
                let kind = if has_bindless { "atomic" } else { "opaque" };
                self.error(
                    loc,
                    format_args!("out and inout parameters cannot contain {kind} variables"),
                );
            } else if ty.is_array() {
                let problem = "arrays cannot be out or inout parameters";
                self.state.check_version(120, 100, loc, problem);
            }
        }
        Some(var)
    }

    #[doc(alias = "parameters_to_hir")]
    fn parameters(&mut self, parameters: &[Parameter], is_definition: bool) -> Vec<VarId> {
        let mut result = Vec::new();
        let mut void = None;
        for parameter in parameters {
            result.extend(self.parameter(parameter, is_definition, &mut void));
        }
        if let Some(loc) = void.filter(|_| parameters.len() > 1) {
            self.error(loc, "`void' parameter must be only parameter");
        }
        result
    }

    fn check_return_type(&mut self, name: &str, qual: &Qualifier, ty: Type, loc: Loc) {
        let mut subroutine_only = Flags::SUBROUTINE;
        if self.state.has_explicit_uniform_location() {
            subroutine_only |= Flags::EXPLICIT_INDEX;
        }
        let has_bindless = self.state.has_bindless();
        if !(qual.flags & !subroutine_only).is_empty() {
            self.error(
                loc,
                format_args!("function `{name}' return type has qualifiers"),
            );
        }
        if ty.is_unsized_array() {
            self.error(
                loc,
                format_args!("function `{name}' return type array must be explicitly sized"),
            );
        }
        if self.state.language_version == 100 && ty.contains_array() {
            self.error(
                loc,
                format_args!("function `{name}' return type contains an array"),
            );
        }
        if ty.contains_atomic() || !has_bindless && ty.contains_opaque() {
            let kind = if has_bindless { "atomic" } else { "opaque" };
            self.error(
                loc,
                format_args!("function `{name}' return type can't contain an {kind} type"),
            );
        }
        if ty.is_subroutine() {
            self.error(
                loc,
                format_args!("function `{name}' return type can't be a subroutine type"),
            );
        }
    }

    /// Whether a shader in OpenGL ES may declare a function with this name.
    fn check_builtin_name(&mut self, name: &str, parameters: &[VarId], loc: Loc) -> bool {
        let version = self.state.language_version;
        if !self.state.es_shader {
            return true;
        }
        let Some(builtin) = self.builtins.function(&mut self.ir, name) else {
            return true;
        };
        if version >= 300
            && self.ir[builtin]
                .signatures
                .iter()
                .any(|&sig| self.is_available(sig))
        {
            self.error(
                loc,
                format_args!(
                    "A shader cannot redefine or overload built-in function `{name}' in GLSL ES \
                     3.00"
                ),
            );
            return false;
        }
        self.uses_builtin_functions |= version == 100;
        if version == 100
            && self
                .matching_signature(builtin, &self.derefs(parameters), true)
                .0
                .is_some()
        {
            self.error(
                loc,
                format_args!("A shader cannot redefine built-in function `{name}' in GLSL ES 1.00"),
            );
        }
        true
    }

    fn derefs(&self, vars: &[VarId]) -> Vec<Rvalue> {
        vars.iter().map(|&var| self.ir.deref(var).into()).collect()
    }

    /// The first parameter that has other qualifiers than in an earlier declaration.
    #[doc(alias = "qualifiers_match")]
    fn mismatched_parameter(&self, sig: SigId, parameters: &[VarId]) -> Option<&'static str> {
        let earlier = &self.ir[sig].parameters;
        let (&bad, _) = earlier.iter().zip(parameters).find(|&(&a, &b)| {
            let (a, b) = (&self.ir[a].data, &self.ir[b].data);
            !modes_match(a.mode, b.mode)
                || a.read_only != b.read_only
                || a.interpolation != b.interpolation
                || a.centroid != b.centroid
                || a.sample != b.sample
                || a.patch != b.patch
                || a.memory_read_only != b.memory_read_only
                || a.memory_write_only != b.memory_write_only
                || a.memory_coherent != b.memory_coherent
                || a.memory_volatile != b.memory_volatile
                || a.memory_restrict != b.memory_restrict
        })?;
        Some(self.ir[bad].name())
    }

    /// Declares a function. Gives its signature if there is something to define.
    #[doc(alias = "ast_function")]
    pub(crate) fn function(&mut self, function: &Function, is_definition: bool) -> Option<SigId> {
        let loc = function.loc;
        let name = function.identifier;
        if self.current_function.is_some() && self.state.is_version(120, 100) {
            self.error(
                loc,
                format_args!("declaration of function `{name}' not allowed within function body"),
            );
        }
        self.validate_identifier(name, loc);
        let parameters = self.parameters(&function.parameters, is_definition);
        let full = function.return_type.as_ref()?;
        let qual = &full.qualifier;
        let (ty, type_name) = self.full_type(full);
        let return_type = ty.unwrap_or_else(|| {
            let type_name = type_name.unwrap_or("(null)");
            self.error(
                loc,
                format_args!("function `{name}' has undeclared return type `{type_name}'"),
            );
            Type::ERROR
        });
        if qual.subroutine_list.is_some() && !is_definition {
            self.error(
                loc,
                format_args!("function declaration `{name}' cannot have subroutine prepended"),
            );
        }
        self.check_return_type(name, qual, return_type, loc);

        let function = match self.symbols.function(name) {
            Some(&function) => function,
            None => {
                let function = self.ir.add_function(IrFunction::new(name));
                if !qual.is_subroutine_decl() && !self.symbols.add_function(name, function) {
                    self.error(
                        loc,
                        format_args!("function name `{name}' conflicts with non-function"),
                    );
                    return None;
                }
                self.ir.emit(self.ir.body, Inst::Function(function));
                function
            }
        };
        if !self.check_builtin_name(name, &parameters, loc) {
            return None;
        }
        let types: Vec<_> = parameters.iter().map(|&p| self.ir[p].ty).collect();
        let earlier = self.exact_matching_signature(function, &types);
        if let Some(sig) = earlier {
            if let Some(bad) = self.mismatched_parameter(sig, &parameters) {
                self.error(
                    loc,
                    format_args!(
                        "function `{name}' parameter `{bad}' qualifiers don't match prototype"
                    ),
                );
            }
            if self.ir[sig].return_type != return_type {
                self.error(
                    loc,
                    format_args!("function `{name}' return type doesn't match prototype"),
                );
            }
            if self.ir[sig].is_defined {
                if !is_definition {
                    return None;
                }
                self.error(loc, format_args!("function `{name}' redefined"));
            } else if self.state.language_version == 100 && !is_definition {
                self.error(loc, format_args!("function `{name}' redeclared"));
            }
        }
        if name == "main" {
            if !return_type.is_void() {
                self.error(loc, "main() must return void");
            }
            if !parameters.is_empty() {
                self.error(loc, "main() must not take any parameters");
            }
        }
        let sig = earlier.unwrap_or_else(|| self.ir.add_signature(function, return_type));
        // The names in a definition are the ones that count.
        self.ir[sig].parameters = parameters;
        if qual.subroutine_list.is_some() {
            self.define_subroutine(function, sig, qual, loc);
        }
        if qual.is_subroutine_decl() {
            if !self.symbols.add_type(name, Type::subroutine_instance(name)) {
                self.error(loc, format_args!("type '{name}' previously defined"));
                return None;
            }
            self.subroutine_types.push(function);
            self.ir[function].is_subroutine = true;
        }
        Some(sig)
    }

    /// Reads `subroutine(...)` and `layout(index = ...)` in front of a function.
    fn define_subroutine(&mut self, function: FuncId, sig: SigId, qual: &Qualifier, loc: Loc) {
        if qual.has(Flags::EXPLICIT_INDEX)
            && let Some(index) = self.qualifier_constant(loc, "index", qual.index.as_deref())
        {
            if !self.state.has_explicit_uniform_location() {
                self.error(
                    loc,
                    "subroutine index requires GL_ARB_explicit_uniform_location or GLSL 4.30",
                );
            } else if index >= MAX_SUBROUTINES {
                self.error(
                    loc,
                    format_args!(
                        "invalid subroutine index ({index}) index must be a number between 0 and \
                         GL_MAX_SUBROUTINES - 1 ({})",
                        MAX_SUBROUTINES - 1
                    ),
                );
            } else {
                self.ir[function].subroutine_index = index as i32;
            }
        }
        let return_type = self.ir[sig].return_type;
        let parameters = self.derefs(&self.ir[sig].parameters);
        let mut types = Vec::new();
        for declaration in qual.subroutine_list.iter().flat_map(|l| &l.declarations) {
            let name = declaration.identifier;
            let ty = self.symbols.ty(name);
            if ty.is_none() {
                self.error(
                    loc,
                    format_args!("unknown type '{name}' in subroutine function definition"),
                );
            }
            types.push(ty.unwrap_or(Type::ERROR));
            let Some(prototype) = self.subroutine_type(name) else {
                continue;
            };
            let problem = match self.matching_signature(prototype, &parameters, false).0 {
                None => "signatures do not match",
                Some(sig) if self.ir[sig].return_type != return_type => "return types do not match",
                Some(_) => continue,
            };
            self.error(
                loc,
                format_args!("subroutine type mismatch '{name}' - {problem}\n"),
            );
        }
        self.ir[function].subroutine_types = types;
        self.subroutines.push(function);
    }

    #[doc(alias = "ast_function_definition")]
    pub(crate) fn definition(&mut self, loc: Loc, function: &Function, body: &'a Compound) {
        let Some(sig) = self.function(function, true) else {
            return;
        };
        self.current_function = Some(sig);
        self.found_return = false;
        self.symbols.push_scope();
        for parameter in self.ir[sig].parameters.clone() {
            let name = self.ir[parameter].name();
            if !self.symbols.add_variable(name, parameter) {
                self.error(loc, format_args!("parameter `{name}' redeclared"));
            }
        }
        self.compound(self.ir[sig].body, body);
        self.ir[sig].is_defined = true;
        self.symbols.pop_scope();
        self.current_function = None;
        let ty = self.ir[sig].return_type;
        if !ty.is_void() && !self.found_return {
            let name = self.ir.function_name(sig);
            self.error(
                loc,
                format_args!(
                    "function `{name}' has non-void return type {}, but no return statement",
                    ty.name
                ),
            );
        }
    }
}
