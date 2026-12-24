// SPDX-License-Identifier: MIT
// Copyright © 2013 Intel Corporation

//! The built-in functions with their bodies.
//!
//! Functions of extensions that are never on are not here: `clock2x32ARB`, the interlock functions,
//! `textureSamplesIdenticalEXT` and atomic operations with floats.

mod available;
mod math;
mod memory;
mod texture;

use std::collections::HashMap;

use uam_ast::State;
use uam_ir::build::Emitter;
use uam_ir::{Call, Deref, FuncId, Function, Inst, Ir, Rvalue, SigId, VarMode, int64_function};
use uam_types::Type;

use available::Available;

/// The built-in functions that a shader asked for. They are made when someone needs their name
/// for the first time.
#[doc(alias = "builtin_builder")]
#[derive(Default)]
pub struct Builtins {
    functions: HashMap<String, Option<FuncId>>,
    available: HashMap<SigId, Available>,
}

impl Builtins {
    /// The function with all signatures, also with those that the shader cannot use.
    pub fn function(&mut self, ir: &mut Ir, name: &str) -> Option<FuncId> {
        if let Some(&function) = self.functions.get(name) {
            return function;
        }
        let function = match name.strip_prefix("__builtin_") {
            Some(name) => self.int64_function(ir, name),
            None => self.make(ir, name),
        };
        self.functions.insert(name.to_owned(), function);
        function
    }

    #[doc(alias = "is_builtin_available")]
    pub fn is_available(&self, sig: SigId, state: &State) -> bool {
        self.available.get(&sig).is_none_or(|test| test(state))
    }

    fn int64_function(&mut self, ir: &mut Ir, name: &str) -> Option<FuncId> {
        // The original has no name for this one.
        if name == "udivmod64" {
            return None;
        }
        let function = int64_function(ir, name)?;
        for sig in ir[function].signatures.clone() {
            ir[sig].is_builtin = true;
        }
        Some(function)
    }

    fn make(&mut self, ir: &mut Ir, name: &str) -> Option<FuncId> {
        let function = ir.add_function(Function::new(name));
        let mut maker = Maker {
            builtins: self,
            ir,
            function,
        };
        let found = maker.math(name) || maker.texture(name) || maker.memory(name);
        (found || UNAVAILABLE.contains(&name)).then_some(function)
    }
}

/// Functions of extensions that uam never has. They have no signatures here, the names are for the
/// message about a call.
const UNAVAILABLE: [&str; 10] = [
    "__intrinsic_begin_invocation_interlock",
    "__intrinsic_end_invocation_interlock",
    "__intrinsic_shader_clock",
    "beginInvocationInterlockARB",
    "beginInvocationInterlockNV",
    "clock2x32ARB",
    "clockARB",
    "endInvocationInterlockARB",
    "endInvocationInterlockNV",
    "textureSamplesIdenticalEXT",
];

/// Adds signatures to a function.
struct Maker<'a> {
    builtins: &'a mut Builtins,
    ir: &'a mut Ir,
    function: FuncId,
}

impl Maker<'_> {
    /// Adds a parameter. In front of the name can stand `out` or `const`.
    fn parameter(&mut self, sig: SigId, ty: Type, name: &str) -> Deref {
        let (mode, name) = match name.split_once(' ') {
            Some(("out", name)) => (VarMode::FunctionOut, name),
            Some((_, name)) => (VarMode::ConstIn, name),
            None => (VarMode::FunctionIn, name),
        };
        let parameter = self.ir.new_var(ty, name, mode);
        self.ir[sig].parameters.push(parameter);
        self.ir.deref(parameter)
    }

    /// Adds a signature without a body.
    #[doc(alias = "new_sig")]
    fn signature(
        &mut self,
        available: Available,
        result: Type,
        parameters: &[(Type, &str)],
    ) -> SigId {
        let sig = self.ir.add_signature(self.function, result);
        self.ir[sig].is_builtin = true;
        for &(ty, name) in parameters {
            self.parameter(sig, ty, name);
        }
        self.builtins.available.insert(sig, available);
        sig
    }

    /// Where the body of a signature goes.
    fn body(&mut self, sig: SigId) -> Emitter<'_> {
        self.ir[sig].is_defined = true;
        let list = self.ir[sig].body;
        Emitter::end(self.ir, list)
    }

    /// Adds a signature with instructions that `body` makes.
    fn define<const N: usize>(
        &mut self,
        available: Available,
        result: Type,
        parameters: [(Type, &str); N],
        body: impl FnOnce(&mut Emitter<'_>, [Deref; N]),
    ) -> SigId {
        let sig = self.signature(available, result, &parameters);
        let derefs = std::array::from_fn(|i| self.ir.deref(self.ir[sig].parameters[i]));
        body(&mut self.body(sig), derefs);
        sig
    }

    /// Adds a signature that returns the value that `body` makes.
    fn value<const N: usize>(
        &mut self,
        available: Available,
        result: Type,
        parameters: [(Type, &str); N],
        body: impl FnOnce(&mut Emitter<'_>, [Deref; N]) -> Rvalue,
    ) -> SigId {
        self.define(available, result, parameters, |to, parameters| {
            let value = body(to, parameters);
            to.emit(Inst::Return(Some(value)));
        })
    }

    /// Gives a signature a body that only calls the intrinsic function with the same parameters.
    fn call_intrinsic(&mut self, sig: SigId, intrinsic: &str) {
        let args: Vec<_> = self.ir[sig]
            .parameters
            .iter()
            .map(|&parameter| self.ir.deref(parameter).into())
            .collect();
        let callee = self.intrinsic(intrinsic, &args);
        let result = self.ir[sig].return_type;
        let mut to = self.body(sig);
        let result = (!result.is_void()).then(|| to.temp(result));
        to.emit(Inst::Call(Call {
            callee,
            return_deref: result.map(Rvalue::from),
            args,
            sub_var: None,
        }));
        if let Some(result) = result {
            to.emit(Inst::Return(Some(result.into())));
        }
    }

    /// The signature of an intrinsic function for these arguments.
    fn intrinsic(&mut self, name: &str, args: &[Rvalue]) -> SigId {
        let function = self
            .builtins
            .function(self.ir, name)
            .unwrap_or_else(|| panic!("there is no {name}"));
        let matches = |&&sig: &&SigId| {
            let parameters = &self.ir[sig].parameters;
            parameters.len() == args.len()
                && parameters
                    .iter()
                    .zip(args)
                    .all(|(&parameter, arg)| self.ir[parameter].ty == arg.ty())
        };
        *self.ir[function]
            .signatures
            .iter()
            .find(matches)
            .unwrap_or_else(|| panic!("{name} has no signature for {args:?}"))
    }
}

#[cfg(test)]
mod tests {
    use uam_types::Stage;

    use super::*;

    #[test]
    fn names() {
        let mut ir = Ir::default();
        let mut builtins = Builtins::default();
        for name in ["vote_all", "memory_barrier", "atomic", "image", "main", ""] {
            assert_eq!(builtins.function(&mut ir, name), None, "{name}");
        }
        let atan = builtins.function(&mut ir, "atan").unwrap();
        assert_eq!(builtins.function(&mut ir, "atan"), Some(atan));
        assert_eq!(ir[atan].signatures.len(), 8);
    }

    #[test]
    fn overloads() {
        let mut ir = Ir::default();
        let mut builtins = Builtins::default();
        let mut state = State::new(Stage::Vertex);
        state.language_version = 330;
        let mut count = |state: &State, name| {
            let function = builtins.function(&mut ir, name).unwrap();
            ir[function]
                .signatures
                .iter()
                .filter(|&&sig| builtins.is_available(sig, state))
                .count()
        };
        assert_eq!(count(&state, "texture"), 27);
        assert_eq!(count(&state, "min"), 21);
        assert_eq!(count(&state, "imageAtomicExchange"), 0);
        state.stage = Stage::Fragment;
        state.language_version = 460;
        assert_eq!(count(&state, "texture"), 56);
        assert_eq!(count(&state, "min"), 28);
        assert_eq!(count(&state, "imageAtomicExchange"), 33);
    }
}
