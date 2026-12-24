// SPDX-License-Identifier: MIT
// Copyright (C) 2016 Intel Corporation

//! Functions that calculate with 64-bit integers in two halves, the lower one first.

use uam_types::Type;

use crate::build::*;
use crate::{Deref, FuncId, Function, Inst, Ir, List, Op, Rvalue, VarMode};

/// Adds the function `__builtin_<name>`, which has one signature. The names are `umul64`,
/// `sign64`, `udivmod64`, `udiv64`, `idiv64`, `umod64` and `imod64`.
#[doc(alias = "generate_ir")]
pub fn int64_function(ir: &mut Ir, name: &str) -> Option<FuncId> {
    let (result, parameters): (_, &[_]) = match name {
        "umul64" => (Type::UVEC2, &["a", "b"]),
        "sign64" => (Type::IVEC2, &["a"]),
        "udivmod64" => (Type::UVEC4, &["n", "d"]),
        "udiv64" | "umod64" => (Type::UVEC2, &["n", "d"]),
        "idiv64" | "imod64" => (Type::IVEC2, &["_n", "_d"]),
        _ => return None,
    };
    let function = ir.add_function(Function::new(&format!("__builtin_{name}")));
    let sig = ir.add_signature(function, result);
    ir[sig].is_defined = true;
    let ty = if result.base == Type::INT.base {
        Type::IVEC2
    } else {
        Type::UVEC2
    };
    for parameter in parameters {
        let parameter = ir.new_var(ty, parameter, VarMode::FunctionIn);
        ir[sig].parameters.push(parameter);
    }
    let list = ir[sig].body;
    let a = ir.deref(ir[sig].parameters[0]);
    let b = ir.deref(*ir[sig].parameters.last()?);
    let mut body = Emitter::end(ir, list);
    let value = match name {
        "umul64" => umul64(&mut body, a, b),
        "sign64" => sign64(&mut body, a),
        "udivmod64" => {
            let (quotient, rest) = divide(&mut body, a, a, b);
            join(&mut body, quotient, rest).into()
        }
        "udiv64" | "umod64" => {
            let n = body.temp_with(a);
            let (quotient, rest) = divide(&mut body, a, n, b);
            if name == "udiv64" {
                quotient.into()
            } else {
                let all = join(&mut body, quotient, rest);
                upper_half(all)
            }
        }
        _ => divide_signed(&mut body, a, b, name == "imod64"),
    };
    body.emit(Inst::Return(Some(value)));
    Some(function)
}

fn local(body: &mut Emitter<'_>, ty: Type, name: &str) -> Deref {
    let var = body.ir.new_var(ty, name, VarMode::Auto);
    body.emit(Inst::Variable(var));
    body.ir.deref(var)
}

/// Runs `make` with an emitter for a new list.
fn list(body: &mut Emitter<'_>, make: impl FnOnce(&mut Emitter<'_>)) -> List {
    let list = body.ir.new_list();
    make(&mut Emitter::end(body.ir, list));
    list
}

fn when(body: &mut Emitter<'_>, condition: Rvalue, then: impl FnOnce(&mut Emitter<'_>)) {
    let then = list(body, then);
    let otherwise = body.ir.new_list();
    body.emit(Inst::If(condition, then, otherwise));
}

fn umul64(body: &mut Emitter<'_>, a: Deref, b: Deref) -> Rvalue {
    let result = local(body, Type::UVEC2, "result");
    body.set_masked(result, imul_high(swizzle_x(a), swizzle_x(b)), 2);
    body.set_masked(result, mul(swizzle_x(a), swizzle_x(b)), 1);
    let cross = add(
        mul(swizzle_x(a), swizzle_y(b)),
        mul(swizzle_y(a), swizzle_x(b)),
    );
    body.set_masked(result, add(swizzle_y(result), cross), 2);
    result.into()
}

fn sign64(body: &mut Emitter<'_>, a: Deref) -> Rvalue {
    let result = local(body, Type::IVEC2, "result");
    body.set_masked(result, rshift(swizzle_y(a), 31), 2);
    let not_zero = nequal(bit_or(swizzle_x(a), swizzle_y(a)), 0);
    body.set_masked(result, bit_or(swizzle_y(result), b2i(not_zero)), 1);
    result.into()
}

/// The quotient and the rest of `n / d`. `n` is `first_n` at the start and changes.
fn divide(body: &mut Emitter<'_>, first_n: Deref, n: Deref, d: Deref) -> (Deref, Deref) {
    let i = local(body, Type::INT, "i");
    let n64 = local(body, Type::UINT64_T, "n64");
    let log2_denom = local(body, Type::INT, "log2_denom");
    let quot = local(body, Type::UVEC2, "quot");
    body.set(quot, crate::Constant::zero(Type::UVEC2));
    body.set(log2_denom, add(unop(Op::FindMsb, swizzle_y(d)), 32));

    // With a small divisor the upper half of the quotient needs only 32-bit numbers.
    let small = logic_and(
        equal(swizzle_y(d), 0u32),
        gequal(swizzle_y(first_n), swizzle_x(d)),
    );
    when(body, small, |body| {
        let i = local(body, Type::INT, "i");
        let msb = body.temp_with(unop(Op::FindMsb, swizzle_x(d)));
        body.set(log2_denom, msb);
        long_division(body, i, 31, msb, swizzle_x(d), n, swizzle_y(n), 2, quot);
    });

    let d64 = body.temp_with(unop(Op::PackUint2x32, d));
    body.set(n64, unop(Op::PackUint2x32, n));
    long_division(body, i, 63, log2_denom, d64, n64, n64, 1, quot);
    (quot, n64)
}

/// Finds 32 bits of the quotient, the highest first. `rest` is the part of `to` that `d` is taken
/// from, and `mask` is the component of `to` and `quot` that is written.
#[expect(clippy::too_many_arguments)]
fn long_division(
    body: &mut Emitter<'_>,
    i: Deref,
    top: i32,
    log2_denom: Deref,
    d: impl Into<Rvalue>,
    to: Deref,
    rest: impl Into<Rvalue>,
    mask: u32,
    quot: Deref,
) {
    let (d, rest) = (d.into(), rest.into());
    let step = |body: &mut Emitter<'_>, d: Rvalue, bit: Rvalue| {
        body.set_masked(to, sub(rest.clone(), d), mask);
        let bits = if mask == 1 {
            swizzle_x(quot)
        } else {
            swizzle_y(quot)
        };
        body.set_masked(quot, bit_or(bits, bit), mask);
    };
    body.set(i, 31);
    let round = list(body, |body| {
        when(body, less(i, 1), |body| {
            body.emit(Inst::Break);
        });
        let fits = logic_and(
            lequal(log2_denom, sub(top, i)),
            lequal(lshift(d.clone(), i), rest.clone()),
        );
        when(body, fits, |body| {
            step(body, lshift(d.clone(), i), lshift(1u32, i));
        });
        body.set(i, add(i, -1));
    });
    body.emit(Inst::Loop(round));
    when(body, lequal(d.clone(), rest.clone()), |body| {
        step(body, d.clone(), 1u32.into());
    });
}

/// Puts two numbers into one vector.
fn join(body: &mut Emitter<'_>, lower: Deref, upper: Deref) -> Deref {
    let all = body.temp(Type::UVEC4);
    body.set_masked(all, lower, 0b0011);
    body.set_masked(all, unop(Op::UnpackUint2x32, upper), 0b1100);
    all
}

fn upper_half(all: Deref) -> Rvalue {
    Rvalue::swizzle(all, [2, 3, 0, 0], 2)
}

fn divide_signed(body: &mut Emitter<'_>, n: Deref, d: Deref, want_rest: bool) -> Rvalue {
    let negate = local(body, Type::BOOL, "negate");
    body.set(negate, nequal(less(swizzle_y(n), 0), less(swizzle_y(d), 0)));
    let mut unsigned = |value: Deref| {
        let value = unop(Op::I642u64, abs(unop(Op::PackInt2x32, value)));
        body.temp_with(unop(Op::UnpackUint2x32, value))
    };
    let (n, d) = (unsigned(n), unsigned(d));
    let (quotient, rest) = divide(body, n, n, d);
    let value = if want_rest {
        let all = join(body, quotient, rest);
        upper_half(all)
    } else {
        quotient.into()
    };
    let result = body.temp(Type::IVEC2);
    let negated = neg(unop(Op::U642i64, unop(Op::PackUint2x32, value.clone())));
    let then = list(body, |body| {
        body.set(result, unop(Op::UnpackInt2x32, negated));
    });
    let otherwise = list(body, |body| body.set(result, unop(Op::U2i, value)));
    body.emit(Inst::If(negate.into(), then, otherwise));
    result.into()
}
