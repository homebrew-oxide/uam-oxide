// SPDX-License-Identifier: MIT
// Copyright © 2010 Intel Corporation

//! The choice between the signatures of a function.

use uam_ast::Extension::*;
use uam_ir::{FuncId, Rvalue, SigId, VarId, VarMode};
use uam_types::Type;

use crate::Hir;

/// How an argument fits. Values that come first are better.
#[doc(alias = "parameter_match_t")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    Exact,
    FloatToDouble,
    IntToFloat,
    IntToDouble,
    Other,
}

impl Match {
    #[doc(alias = "get_parameter_match_type")]
    fn new(from: Type, to: Type) -> Self {
        if from == to {
            Self::Exact
        } else if to.is_double() {
            if from.is_float() {
                Self::FloatToDouble
            } else {
                Self::IntToDouble
            }
        } else if to.is_float() {
            Self::IntToFloat
        } else {
            Self::Other
        }
    }

    #[doc(alias = "is_better_parameter_match")]
    fn is_better(self, other: Self) -> bool {
        if self >= Self::IntToFloat && other == Self::Other {
            return false;
        }
        self < other
    }
}

impl Hir<'_> {
    pub(crate) fn is_available(&self, sig: SigId) -> bool {
        !self.ir[sig].is_builtin || self.builtins.is_available(sig, self.state)
    }

    /// The type that an argument has in front of its conversion, and the one behind it.
    fn conversion(&self, parameter: VarId, arg: &Rvalue) -> (Type, Type) {
        let parameter = &self.ir[parameter];
        if parameter.data.mode == VarMode::FunctionOut {
            (parameter.ty, arg.ty())
        } else {
            (arg.ty(), parameter.ty)
        }
    }

    /// Whether the arguments fit, and whether they fit without a conversion.
    #[doc(alias = "parameter_lists_match")]
    fn matches(&self, sig: SigId, args: &[Rvalue]) -> Option<bool> {
        let parameters = &self.ir[sig].parameters;
        if parameters.len() != args.len() {
            return None;
        }
        let mut is_exact = true;
        for (&parameter, arg) in parameters.iter().zip(args) {
            let (from, to) = self.conversion(parameter, arg);
            if from == to {
                continue;
            }
            is_exact = false;
            if self.ir[parameter].data.mode == VarMode::FunctionInout
                || !from.can_implicitly_convert_to(to, Some(self.state.conversion_rules()))
            {
                return None;
            }
        }
        Some(is_exact)
    }

    /// Whether a signature is better than each other one for some argument and worse for none.
    fn is_best_inexact_overload(&self, sig: SigId, all: &[SigId], args: &[Rvalue]) -> bool {
        all.iter().filter(|&&other| other != sig).all(|&other| {
            let mut is_better = false;
            let pairs = self.ir[sig]
                .parameters
                .iter()
                .zip(&self.ir[other].parameters);
            for ((&a, &b), arg) in pairs.zip(args) {
                let (from, to) = self.conversion(a, arg);
                let a = Match::new(from, to);
                let (from, to) = self.conversion(b, arg);
                let b = Match::new(from, to);
                is_better |= a.is_better(b);
                if b.is_better(a) {
                    return false;
                }
            }
            is_better
        })
    }

    fn choose_best_inexact_overload(&self, all: &[SigId], args: &[Rvalue]) -> Option<SigId> {
        if let [] | [_] = all {
            return all.first().copied();
        }
        let has_ranking = self.state.is_version(400, 0)
            || self.state.has(ARB_gpu_shader5)
            || self.state.has(MESA_shader_integer_functions)
            || self.state.has(EXT_shader_implicit_conversions);
        all.iter()
            .copied()
            .find(|&sig| has_ranking && self.is_best_inexact_overload(sig, all, args))
    }

    /// The signature for a call with these arguments, and whether it fits without a conversion.
    pub(crate) fn matching_signature(
        &self,
        function: FuncId,
        args: &[Rvalue],
        allow_builtins: bool,
    ) -> (Option<SigId>, bool) {
        let mut inexact = Vec::new();
        for &sig in &self.ir[function].signatures {
            if self.ir[sig].is_builtin && !(allow_builtins && self.is_available(sig)) {
                continue;
            }
            match self.matches(sig, args) {
                Some(true) => return (Some(sig), true),
                Some(false) => inexact.push(sig),
                None => {}
            }
        }
        (self.choose_best_inexact_overload(&inexact, args), false)
    }

    /// The signature with parameters of exactly these types.
    pub(crate) fn exact_matching_signature(
        &self,
        function: FuncId,
        types: &[Type],
    ) -> Option<SigId> {
        self.ir[function].signatures.iter().copied().find(|&sig| {
            let parameters = &self.ir[sig].parameters;
            self.is_available(sig)
                && parameters.len() == types.len()
                && parameters
                    .iter()
                    .zip(types)
                    .all(|(&parameter, &ty)| self.ir[parameter].ty == ty)
        })
    }
}
