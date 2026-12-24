// SPDX-License-Identifier: MIT
// Copyright © 2013 Intel Corporation

//! Functions that only calculate.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::iter::zip;

use uam_ir::build::*;
use uam_ir::{Constant, Deref, Inst, Op, Rvalue};
use uam_types::{BaseType, Type};

use super::Maker;
use super::available::*;

const VEC: [Type; 4] = [Type::FLOAT, Type::VEC2, Type::VEC3, Type::VEC4];
const DVEC: [Type; 4] = [Type::DOUBLE, Type::DVEC2, Type::DVEC3, Type::DVEC4];
const IVEC: [Type; 4] = [Type::INT, Type::IVEC2, Type::IVEC3, Type::IVEC4];
const UVEC: [Type; 4] = [Type::UINT, Type::UVEC2, Type::UVEC3, Type::UVEC4];
const BVEC: [Type; 4] = [Type::BOOL, Type::BVEC2, Type::BVEC3, Type::BVEC4];
const I64VEC: [Type; 4] = [Type::INT64_T, Type::I64VEC2, Type::I64VEC3, Type::I64VEC4];
const U64VEC: [Type; 4] = [Type::UINT64_T, Type::U64VEC2, Type::U64VEC3, Type::U64VEC4];
const MAT: [Type; 9] = [
    Type::MAT2,
    Type::MAT3,
    Type::MAT4,
    Type::MAT2X3,
    Type::MAT2X4,
    Type::MAT3X2,
    Type::MAT3X4,
    Type::MAT4X2,
    Type::MAT4X3,
];
const DMAT: [Type; 9] = [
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

/// The types of overloads with who can use them.
type Types = Vec<(Available, Type)>;

fn types(groups: &[(Available, &[Type])]) -> Types {
    groups
        .iter()
        .flat_map(|&(available, types)| types.iter().map(move |&ty| (available, ty)))
        .collect()
}

/// Vectors of floats and of doubles.
fn floats(available: Available) -> Types {
    types(&[(available, &VEC), (fp64, &DVEC)])
}

/// Vectors of signed numbers.
fn signed() -> Types {
    types(&[
        (always, &VEC),
        (always, &IVEC),
        (fp64, &DVEC),
        (int64, &I64VEC),
    ])
}

/// What two vectors of the same type can be compared for.
fn compared(bools: bool) -> Types {
    let bools: &[_] = if bools { &BVEC[1..] } else { &[] };
    types(&[
        (always, &VEC[1..]),
        (always, &IVEC[1..]),
        (v130, &UVEC[1..]),
        (always, bools),
        (fp64, &DVEC[1..]),
        (int64, &I64VEC),
        (int64, &U64VEC),
    ])
}

/// A vector with a scalar or with a second vector.
fn mixed(groups: &[(Available, [Type; 4])]) -> Vec<(Available, Type, Type)> {
    let mut all = Vec::new();
    for &(available, types) in groups {
        all.extend(types.map(|ty| (available, ty, types[0])));
        all.extend(types[1..].iter().map(|&ty| (available, ty, ty)));
    }
    all
}

const FLOAT_GROUPS: [(Available, [Type; 4]); 2] = [(always, VEC), (fp64, DVEC)];
const NUMBER_GROUPS: [(Available, [Type; 4]); 6] = [
    (always, VEC),
    (always, IVEC),
    (v130, UVEC),
    (fp64, DVEC),
    (int64, I64VEC),
    (int64, U64VEC),
];

/// The type with the same number of components in one of the lists above.
fn sized(types: [Type; 4], like: Type) -> Type {
    types[usize::from(like.vector_elements) - 1]
}

/// A constant that is a double if `ty` is made of doubles.
#[doc(alias = "IMM_FP")]
fn number(ty: Type, value: f64) -> Rvalue {
    if ty.is_double() {
        value.into()
    } else {
        (value as f32).into()
    }
}

#[doc(alias = "imm")]
fn floats_like(ty: Type, value: f32) -> Constant {
    Constant::floats(value, ty.vector_elements.into())
}

fn vector(ty: Type, values: [f32; 4]) -> Constant {
    let mut constant = Constant::zero(ty);
    for (i, value) in values
        .into_iter()
        .take(ty.components() as usize)
        .enumerate()
    {
        constant.set_f32(i, value);
    }
    constant
}

#[doc(alias = "array_ref")]
fn column(matrix: Deref, column: u32) -> Rvalue {
    Rvalue::index(matrix, column as i32)
}

fn component(vector: impl Into<Rvalue>, component: u32) -> Rvalue {
    Rvalue::swizzle(vector, [component as u8, 0, 0, 0], 1)
}

#[doc(alias = "matrix_elt")]
fn element(matrix: Deref, column_index: u32, row: u32) -> Rvalue {
    component(column(matrix, column_index), row)
}

/// The determinant of what two columns have in two rows.
fn minor(m: Deref, c0: u32, r0: u32, c1: u32, r1: u32) -> Rvalue {
    sub(
        mul(element(m, c0, r0), element(m, c1, r1)),
        mul(element(m, c1, r0), element(m, c0, r1)),
    )
}

fn repeated(value: impl Into<Rvalue>, components: u32) -> Rvalue {
    Rvalue::swizzle(value, [0; 4], components)
}

fn negated(value: Rvalue, yes: bool) -> Rvalue {
    if yes { neg(value) } else { value }
}

fn asin(x: Deref, p0: f32, p1: f32) -> Rvalue {
    let factor = add(FRAC_PI_4 - 1.0, mul(abs(x), add(p0, mul(abs(x), p1))));
    let polynomial = add(FRAC_PI_2, mul(abs(x), factor));
    mul(
        sign(x),
        sub(FRAC_PI_2, mul(sqrt(sub(1.0f32, abs(x))), polynomial)),
    )
}

fn atan(to: &mut Emitter<'_>, ty: Type, result: Deref, y_over_x: Rvalue) {
    let y_over_x = || y_over_x.clone();
    let x = to.temp_with(div(
        min2(abs(y_over_x()), 1.0f32),
        max2(abs(y_over_x()), 1.0f32),
    ));
    let tmp = to.temp_with(mul(x, x));
    let mut sum = add(mul(-0.012_132_321_5f32, tmp), 0.053_681_378f32);
    for (factor, minus) in [
        (0.117_350_32f32, true),
        (0.193_892_5, false),
        (0.332_675_64, true),
        (0.999_979_3, false),
    ] {
        let product = mul(sum, tmp);
        sum = if minus {
            sub(product, factor)
        } else {
            add(product, factor)
        };
    }
    to.set(tmp, mul(sum, x));
    let outside = b2f(greater(abs(y_over_x()), floats_like(ty, 1.0)));
    let mirrored = add(mul(tmp, -2.0f32), FRAC_PI_2);
    to.set(tmp, add(tmp, mul(outside, mirrored)));
    to.set(result, mul(tmp, sign(y_over_x())));
}

fn atan2(to: &mut Emitter<'_>, ty: Type, y: Deref, x: Deref) -> Rvalue {
    let all = |value| floats_like(ty, value);
    let flip = to.temp_with(gequal(all(0.0), x));
    let s = to.temp_with(csel(flip, abs(x), y));
    let t = to.temp_with(csel(flip, y, abs(x)));
    // The quotient must not become 0 because the reciprocal of a huge number is too small.
    let scale = to.temp_with(csel(gequal(abs(t), all(1e18)), all(0.25), all(1.0)));
    let rcp_scaled_t = to.temp_with(rcp(mul(t, scale)));
    let s_over_t = mul(mul(s, scale), rcp_scaled_t);
    let tan = csel(equal(abs(x), abs(y)), all(1.0), abs(s_over_t));
    let arc = to.temp(ty);
    atan(to, ty, arc, tan);
    to.set(arc, add(arc, mul(b2f(flip), FRAC_PI_2)));
    csel(less(min2(y, rcp_scaled_t), all(0.0)), neg(arc), arc)
}

fn step(to: &mut Emitter<'_>, edge: Deref, x: Deref) -> Rvalue {
    let t = to.temp(x.ty);
    let reached = |x: Rvalue, edge: Rvalue| {
        let reached = b2f(gequal(x, edge));
        if t.ty.is_double() {
            f2d(reached)
        } else {
            reached
        }
    };
    if x.ty.is_scalar() {
        to.set(t, reached(x.into(), edge.into()));
        return t.into();
    }
    for i in 0..x.ty.components() {
        let edge = if edge.ty.is_scalar() {
            edge.into()
        } else {
            component(edge, i)
        };
        to.set_masked(t, reached(component(x, i), edge), 1 << i);
    }
    t.into()
}

fn refract(to: &mut Emitter<'_>, i: Deref, n: Deref, eta: Deref) {
    let ty = i.ty;
    let n_dot_i = to.temp_with(dot(n, i));
    let rest = sub(number(ty, 1.0), mul(n_dot_i, n_dot_i));
    let k = to.temp_with(sub(number(ty, 1.0), mul(eta, mul(eta, rest))));
    let refracted = sub(mul(eta, i), mul(add(mul(eta, n_dot_i), sqrt(k)), n));
    return_either(
        to,
        less(k, number(ty, 0.0)),
        Constant::zero(ty).into(),
        refracted,
    );
}

fn return_either(to: &mut Emitter<'_>, condition: Rvalue, then: Rvalue, otherwise: Rvalue) {
    let [then, otherwise] = [then, otherwise].map(|value| {
        let list = to.ir.new_list();
        to.ir.emit(list, Inst::Return(Some(value)));
        list
    });
    to.emit(Inst::If(condition, then, otherwise));
}

/// The determinants of all halves of a 4x4 matrix that its inverse needs.
fn sub_factors(to: &mut Emitter<'_>, m: Deref) -> [Deref; 19] {
    const PLACES: [[u32; 4]; 19] = [
        [2, 2, 3, 3],
        [2, 1, 3, 3],
        [2, 1, 3, 2],
        [2, 0, 3, 3],
        [2, 0, 3, 2],
        [2, 0, 3, 1],
        [1, 2, 3, 3],
        [1, 1, 3, 3],
        [1, 1, 3, 2],
        [1, 0, 3, 3],
        [1, 0, 3, 2],
        [1, 1, 3, 3],
        [1, 0, 3, 1],
        [1, 2, 2, 3],
        [1, 1, 2, 3],
        [1, 1, 2, 2],
        [1, 0, 2, 3],
        [1, 0, 2, 2],
        [1, 0, 2, 1],
    ];
    let factors = PLACES.map(|_| to.temp(m.ty.base_type()));
    for (factor, [c0, r0, c1, r1]) in zip(factors, PLACES) {
        to.set(factor, minor(m, c0, r0, c1, r1));
    }
    factors
}

/// An element of the adjugate of a 4x4 matrix.
fn adjugate4(m: Deref, factors: &[Deref; 19], column: u32, row: u32) -> Rvalue {
    const FACTORS: [[[usize; 3]; 4]; 3] = [
        [[0, 1, 2], [0, 3, 4], [1, 3, 5], [2, 4, 5]],
        [[6, 7, 8], [6, 9, 10], [11, 9, 12], [8, 10, 12]],
        [[13, 14, 15], [13, 16, 17], [14, 16, 18], [15, 17, 18]],
    ];
    let from = u32::from(row == 0);
    let mut rows = (0..4).filter(|&r| r != column);
    let mut products = FACTORS[row.saturating_sub(1) as usize][column as usize]
        .into_iter()
        .zip(&mut rows)
        .map(|(factor, r)| mul(element(m, from, r), factors[factor]));
    let [Some(a), Some(b), Some(c)] = std::array::from_fn(|_| products.next()) else {
        unreachable!("there are three other rows");
    };
    negated(add(sub(a, b), c), (row + column) % 2 == 1)
}

fn determinant(to: &mut Emitter<'_>, m: Deref) -> Rvalue {
    match m.ty.matrix_columns {
        2 => minor(m, 0, 0, 1, 1),
        3 => {
            let minor = |r0, r1| {
                sub(
                    mul(element(m, 1, r0), element(m, 2, r1)),
                    mul(element(m, 1, r1), element(m, 2, r0)),
                )
            };
            add(
                sub(
                    mul(element(m, 0, 0), minor(1, 2)),
                    mul(element(m, 0, 1), minor(0, 2)),
                ),
                mul(element(m, 0, 2), minor(0, 1)),
            )
        }
        _ => {
            let factors = sub_factors(to, m);
            let adj_0 = to.temp(m.ty.column_type());
            for i in 0..4 {
                to.set_masked(adj_0, adjugate4(m, &factors, i, 0), 1 << i);
            }
            dot(column(m, 0), adj_0)
        }
    }
}

fn inverse(to: &mut Emitter<'_>, m: Deref) -> Rvalue {
    let (adj, det) = match m.ty.matrix_columns {
        2 => {
            let adj = to.temp(m.ty);
            for (c, r) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let value = if c == r {
                    element(m, 1 - c, 1 - r)
                } else {
                    neg(element(m, c, r))
                };
                to.set_masked(column(adj, c), value, 1 << r);
            }
            (adj, minor(m, 0, 0, 1, 1))
        }
        3 => {
            const ROWS: [(u32, u32); 3] = [(1, 2), (0, 2), (0, 1)];
            let factors = ROWS.map(|_| to.temp(m.ty.base_type()));
            for (factor, (r0, r1)) in zip(factors, ROWS) {
                to.set(factor, minor(m, 1, r0, 2, r1));
            }
            let adj = to.temp(m.ty);
            for (row, c1) in [(0, 0), (1, 2), (2, 1)] {
                for (c, (r0, r1)) in (0..).zip(ROWS) {
                    let value = if row == 0 {
                        factors[c as usize].into()
                    } else {
                        minor(m, 0, r0, c1, r1)
                    };
                    let value = negated(value, (row + c) % 2 == 1);
                    to.set_masked(column(adj, c), value, 1 << row);
                }
            }
            let [a, b, c] = std::array::from_fn(|i| mul(element(m, 0, i as u32), factors[i]));
            (adj, add(sub(a, b), c))
        }
        _ => {
            let factors = sub_factors(to, m);
            let adj = to.temp(m.ty);
            for row in 0..4 {
                for c in 0..4 {
                    let value = adjugate4(m, &factors, c, row);
                    to.set_masked(column(adj, c), value, 1 << row);
                }
            }
            let [a, b, c, d] =
                std::array::from_fn(|i| mul(element(m, 0, i as u32), element(adj, i as u32, 0)));
            (adj, add(a, add(b, add(c, d))))
        }
    };
    div(adj, det)
}

/// Makes several numbers out of the one that the noise operation gives.
fn noise(to: &mut Emitter<'_>, p: Deref, components: u32) -> Rvalue {
    const FIRST: [f32; 4] = [601.0, 313.0, 29.0, 277.0];
    const SECOND: [f32; 4] = [1559.0, 113.0, 1861.0, 797.0];
    let noise = |p: Rvalue| unop(Op::Noise, p);
    let moved = |p: Deref, by| add(p, vector(p.ty, by));
    let mut values = vec![noise(p.into()), noise(moved(p, FIRST))];
    match components {
        2 => {}
        3 => values.push(noise(moved(p, SECOND))),
        _ => {
            let p = to.temp_with(moved(p, SECOND));
            values.extend([noise(p.into()), noise(moved(p, FIRST))]);
        }
    }
    let temps: Vec<_> = values.iter().map(|_| to.temp(Type::FLOAT)).collect();
    let all = to.temp(sized(
        VEC,
        Type::instance(BaseType::Float, components, 1, 0, false),
    ));
    for (&temp, value) in zip(&temps, values) {
        to.set(temp, value);
    }
    for (i, temp) in temps.into_iter().enumerate() {
        to.set_masked(all, temp, 1 << i);
    }
    all.into()
}

fn frexp(to: &mut Emitter<'_>, x: Deref, exponent: Deref) -> Rvalue {
    let n = x.ty.vector_elements.into();
    let not_zero = to.temp_with(nequal(abs(x), floats_like(x.ty, 0.0)));
    to.set(exponent, rshift(bitcast_f2i(abs(x)), 23));
    let bias = csel(not_zero, Constant::ints(-126, n), Constant::ints(0, n));
    to.set(exponent, add(exponent, bias));
    let bits = to.temp_with(bitcast_f2u(x));
    to.set(bits, bit_and(bits, Constant::uints(0x807f_ffff, n)));
    let half = csel(
        not_zero,
        Constant::uints(0x3f00_0000, n),
        Constant::uints(0, n),
    );
    to.set(bits, bit_or(bits, half));
    bitcast_u2f(bits)
}

impl Maker<'_> {
    /// Adds signatures with one parameter that do one operation. The result has the same type.
    fn unary(&mut self, op: Op, types: Types) {
        for (available, ty) in types {
            self.value(available, ty, [(ty, "x")], |_, [x]| unop(op, x));
        }
    }

    /// Like [`Maker::unary`] with another type for the result.
    fn convert(&mut self, op: Op, available: Available, from: [Type; 4], to: [Type; 4]) {
        for (from, to) in zip(from, to) {
            self.value(available, to, [(from, "x")], |_, [x]| unop(op, x));
        }
    }

    fn pack(&mut self, op: Op, available: Available, from: Type, to: Type) {
        let name = if from.is_vector() { "v" } else { "p" };
        self.value(available, to, [(from, name)], |_, [v]| unop(op, v));
    }

    fn binary(&mut self, op: Op, types: Vec<(Available, Type, Type)>) {
        for (available, x, y) in types {
            self.value(available, x, [(x, "x"), (y, "y")], |_, [x, y]| {
                binop(op, x, y)
            });
        }
    }

    fn compare(&mut self, op: Op, swap: bool, types: Types) {
        for (available, ty) in types {
            let result = sized(BVEC, ty);
            self.value(available, result, [(ty, "x"), (ty, "y")], |_, [x, y]| {
                let (x, y) = if swap { (y, x) } else { (x, y) };
                binop(op, x, y)
            });
        }
    }

    /// Adds signatures for one parameter with vectors of floats.
    fn function(
        &mut self,
        available: Available,
        name: &str,
        body: impl Fn(&mut Emitter<'_>, Deref) -> Rvalue,
    ) {
        for ty in VEC {
            self.value(available, ty, [(ty, name)], |to, [x]| body(to, x));
        }
    }

    fn fwidth(&mut self, available: Available, x: Op, y: Op) {
        self.function(available, "p", |_, p| add(abs(unop(x, p)), abs(unop(y, p))));
    }

    fn min_max3(&mut self, body: fn(Deref, Deref, Deref) -> Rvalue) {
        for (available, ty) in types(&[(shader_trinary_minmax, &[VEC, IVEC, UVEC].concat())]) {
            let parameters = [(ty, "x"), (ty, "y"), (ty, "z")];
            self.value(available, ty, parameters, |_, [x, y, z]| body(x, y, z));
        }
    }

    /// Adds the signatures of a function that is about numbers. Returns `false` if there is none
    /// with this name.
    pub(super) fn math(&mut self, name: &str) -> bool {
        let gpu_shader5 = gpu_shader5_or_es31_or_integer_functions;
        let all_floats = || types(&[(always, &VEC)]);
        let ints = || types(&[(gpu_shader5, &IVEC), (gpu_shader5, &UVEC)]);
        let matrices = |available| types(&[(available, &MAT), (fp64, &DMAT)]);
        let squares = |available| types(&[(available, &MAT[..3]), (fp64, &DMAT[..3])]);
        match name {
            "radians" => self.function(always, "degrees", |_, x| mul(x, 0.017_453_292f32)),
            "degrees" => self.function(always, "radians", |_, x| mul(x, 57.29578f32)),
            "sin" => self.unary(Op::Sin, all_floats()),
            "cos" => self.unary(Op::Cos, all_floats()),
            "tan" => self.function(always, "theta", |_, x| div(sin(x), cos(x))),
            "asin" => self.function(always, "x", |_, x| asin(x, 0.086_566_724, -0.031_029_55)),
            "acos" => self.function(always, "x", |_, x| {
                sub(FRAC_PI_2, asin(x, 0.081_324_63, -0.023_633_18))
            }),
            "atan" => {
                self.function(always, "y_over_x", |to, y_over_x| {
                    let result = to.temp(y_over_x.ty);
                    atan(to, y_over_x.ty, result, y_over_x.into());
                    result.into()
                });
                for ty in VEC {
                    self.value(always, ty, [(ty, "y"), (ty, "x")], |to, [y, x]| {
                        atan2(to, ty, y, x)
                    });
                }
            }
            "sinh" => self.function(v130, "x", |_, x| mul(0.5f32, sub(exp(x), exp(neg(x))))),
            "cosh" => self.function(v130, "x", |_, x| mul(0.5f32, add(exp(x), exp(neg(x))))),
            "tanh" => self.function(v130, "x", |to, x| {
                let t = to.temp_with(min2(x, 10.0f32));
                let power = || exp(mul(t, 2.0f32));
                div(sub(power(), 1.0f32), add(power(), 1.0f32))
            }),
            "asinh" => self.function(v130, "x", |_, x| {
                mul(sign(x), log(add(abs(x), sqrt(add(mul(x, x), 1.0f32)))))
            }),
            "acosh" => {
                self.function(v130, "x", |_, x| log(add(x, sqrt(sub(mul(x, x), 1.0f32)))));
            }
            "atanh" => self.function(v130, "x", |_, x| {
                mul(0.5f32, log(div(add(1.0f32, x), sub(1.0f32, x))))
            }),
            "pow" => self.binary(Op::Pow, VEC.map(|ty| (always as Available, ty, ty)).into()),
            "exp" => self.unary(Op::Exp, all_floats()),
            "log" => self.unary(Op::Log, all_floats()),
            "exp2" => self.unary(Op::Exp2, all_floats()),
            "log2" => self.unary(Op::Log2, all_floats()),
            "sqrt" => self.unary(Op::Sqrt, floats(always)),
            "inversesqrt" => self.unary(Op::Rsq, floats(always)),
            "abs" => self.unary(Op::Abs, signed()),
            "sign" => self.unary(Op::Sign, signed()),
            "floor" => self.unary(Op::Floor, floats(always)),
            "trunc" => self.unary(Op::Trunc, floats(always)),
            "round" | "roundEven" => self.unary(Op::RoundEven, floats(always)),
            "ceil" => self.unary(Op::Ceil, floats(always)),
            "fract" => self.unary(Op::Fract, floats(always)),
            "mod" => self.binary(Op::Mod, mixed(&FLOAT_GROUPS)),
            "modf" => {
                for (available, ty) in floats(always) {
                    self.value(available, ty, [(ty, "x"), (ty, "out i")], |to, [x, i]| {
                        let t = to.temp_with(trunc(x));
                        to.set(i, t);
                        sub(x, t)
                    });
                }
            }
            "min" => self.binary(Op::Min, mixed(&NUMBER_GROUPS)),
            "max" => self.binary(Op::Max, mixed(&NUMBER_GROUPS)),
            "clamp" => {
                for (available, ty, bound) in mixed(&NUMBER_GROUPS) {
                    let parameters = [(ty, "x"), (bound, "minVal"), (bound, "maxVal")];
                    self.value(available, ty, parameters, |_, [x, low, high]| {
                        clamp(x, low, high)
                    });
                }
            }
            "mix" => {
                for (available, ty, blend) in mixed(&FLOAT_GROUPS) {
                    let parameters = [(ty, "x"), (ty, "y"), (blend, "a")];
                    self.value(available, ty, parameters, |_, [x, y, a]| lrp(x, y, a));
                }
                for (available, ty) in types(&[
                    (v130, &VEC),
                    (fp64, &DVEC),
                    (shader_integer_mix, &IVEC),
                    (shader_integer_mix, &UVEC),
                    (shader_integer_mix, &BVEC),
                    (int64, &I64VEC),
                    (int64, &U64VEC),
                ]) {
                    let parameters = [(ty, "x"), (ty, "y"), (sized(BVEC, ty), "a")];
                    self.value(available, ty, parameters, |_, [x, y, a]| csel(a, y, x));
                }
            }
            "step" => {
                for (available, ty, edge) in mixed(&FLOAT_GROUPS) {
                    self.value(
                        available,
                        ty,
                        [(edge, "edge"), (ty, "x")],
                        |to, [edge, x]| step(to, edge, x),
                    );
                }
            }
            "smoothstep" => {
                for (available, ty, edge) in mixed(&FLOAT_GROUPS) {
                    let parameters = [(edge, "edge0"), (edge, "edge1"), (ty, "x")];
                    self.value(available, ty, parameters, |to, [edge0, edge1, x]| {
                        let part = div(sub(x, edge0), sub(edge1, edge0));
                        let t = to.temp_with(clamp(part, number(ty, 0.0), number(ty, 1.0)));
                        let factor = sub(number(ty, 3.0), mul(number(ty, 2.0), t));
                        mul(t, mul(t, factor))
                    });
                }
            }
            "isnan" => {
                for (available, ty) in floats(v130) {
                    self.value(available, sized(BVEC, ty), [(ty, "x")], |_, [x]| {
                        nequal(x, x)
                    });
                }
            }
            "isinf" => {
                for (available, ty) in floats(v130) {
                    let infinity = if ty.is_double() {
                        Constant::doubles(f64::INFINITY, ty.components())
                    } else {
                        floats_like(ty, f32::INFINITY)
                    };
                    self.value(available, sized(BVEC, ty), [(ty, "x")], |_, [x]| {
                        equal(abs(x), infinity)
                    });
                }
            }
            "floatBitsToInt" => self.convert(Op::BitcastF2i, shader_bit_encoding, VEC, IVEC),
            "floatBitsToUint" => self.convert(Op::BitcastF2u, shader_bit_encoding, VEC, UVEC),
            "intBitsToFloat" => self.convert(Op::BitcastI2f, shader_bit_encoding, IVEC, VEC),
            "uintBitsToFloat" => self.convert(Op::BitcastU2f, shader_bit_encoding, UVEC, VEC),
            "doubleBitsToInt64" => self.convert(Op::BitcastD2i64, int64_fp64, DVEC, I64VEC),
            "doubleBitsToUint64" => self.convert(Op::BitcastD2u64, int64_fp64, DVEC, U64VEC),
            "int64BitsToDouble" => self.convert(Op::BitcastI642d, int64_fp64, I64VEC, DVEC),
            "uint64BitsToDouble" => self.convert(Op::BitcastU642d, int64_fp64, U64VEC, DVEC),
            "packUnorm2x16" => self.pack(
                Op::PackUnorm2x16,
                shader_packing_or_es3_or_gpu_shader5,
                Type::VEC2,
                Type::UINT,
            ),
            "packSnorm2x16" => self.pack(
                Op::PackSnorm2x16,
                shader_packing_or_es3,
                Type::VEC2,
                Type::UINT,
            ),
            "packUnorm4x8" => self.pack(
                Op::PackUnorm4x8,
                shader_packing_or_es31_or_gpu_shader5,
                Type::VEC4,
                Type::UINT,
            ),
            "packSnorm4x8" => self.pack(
                Op::PackSnorm4x8,
                shader_packing_or_es31_or_gpu_shader5,
                Type::VEC4,
                Type::UINT,
            ),
            "unpackUnorm2x16" => self.pack(
                Op::UnpackUnorm2x16,
                shader_packing_or_es3_or_gpu_shader5,
                Type::UINT,
                Type::VEC2,
            ),
            "unpackSnorm2x16" => self.pack(
                Op::UnpackSnorm2x16,
                shader_packing_or_es3,
                Type::UINT,
                Type::VEC2,
            ),
            "unpackUnorm4x8" => self.pack(
                Op::UnpackUnorm4x8,
                shader_packing_or_es31_or_gpu_shader5,
                Type::UINT,
                Type::VEC4,
            ),
            "unpackSnorm4x8" => self.pack(
                Op::UnpackSnorm4x8,
                shader_packing_or_es31_or_gpu_shader5,
                Type::UINT,
                Type::VEC4,
            ),
            "packHalf2x16" => self.pack(
                Op::PackHalf2x16,
                shader_packing_or_es3,
                Type::VEC2,
                Type::UINT,
            ),
            "unpackHalf2x16" => self.pack(
                Op::UnpackHalf2x16,
                shader_packing_or_es3,
                Type::UINT,
                Type::VEC2,
            ),
            "packDouble2x32" => self.pack(Op::PackDouble2x32, fp64, Type::UVEC2, Type::DOUBLE),
            "unpackDouble2x32" => {
                self.pack(Op::UnpackDouble2x32, fp64, Type::DOUBLE, Type::UVEC2);
            }
            "packInt2x32" => self.pack(Op::PackInt2x32, int64, Type::IVEC2, Type::INT64_T),
            "unpackInt2x32" => self.pack(Op::UnpackInt2x32, int64, Type::INT64_T, Type::IVEC2),
            "packUint2x32" => self.pack(Op::PackUint2x32, int64, Type::UVEC2, Type::UINT64_T),
            "unpackUint2x32" => {
                self.pack(Op::UnpackUint2x32, int64, Type::UINT64_T, Type::UVEC2);
            }
            "length" => {
                for (available, ty) in floats(always) {
                    self.value(available, ty.base_type(), [(ty, "x")], |_, [x]| {
                        sqrt(dot(x, x))
                    });
                }
            }
            "distance" => {
                for (available, ty) in floats(always) {
                    let parameters = [(ty, "p0"), (ty, "p1")];
                    self.value(available, ty.base_type(), parameters, |to, [p0, p1]| {
                        if ty.is_scalar() {
                            return abs(sub(p0, p1));
                        }
                        let p = to.temp_with(sub(p0, p1));
                        sqrt(dot(p, p))
                    });
                }
            }
            "dot" => {
                for (available, ty) in floats(always) {
                    let parameters = [(ty, "x"), (ty, "y")];
                    self.value(available, ty.base_type(), parameters, |_, [x, y]| dot(x, y));
                }
            }
            "cross" => {
                for (available, ty) in [(always as Available, Type::VEC3), (fp64, Type::DVEC3)] {
                    self.value(available, ty, [(ty, "a"), (ty, "b")], |_, [a, b]| {
                        let yzx = |v: Deref| Rvalue::swizzle(v, [1, 2, 0, 0], 3);
                        let zxy = |v: Deref| Rvalue::swizzle(v, [2, 0, 1, 0], 3);
                        sub(mul(yzx(a), zxy(b)), mul(zxy(a), yzx(b)))
                    });
                }
            }
            "normalize" => {
                for (available, ty) in floats(always) {
                    self.value(available, ty, [(ty, "x")], |_, [x]| {
                        if ty.is_scalar() {
                            sign(x)
                        } else {
                            mul(x, rsq(dot(x, x)))
                        }
                    });
                }
            }
            // The body is empty in the original too, so the result has no value.
            "ftransform" => {
                self.define(compatibility_vs_only, Type::VEC4, [], |_, []| {});
            }
            "faceforward" => {
                for (available, ty) in floats(always) {
                    let parameters = [(ty, "N"), (ty, "I"), (ty, "Nref")];
                    self.define(available, ty, parameters, |to, [n, i, nref]| {
                        let front = less(dot(nref, i), number(ty, 0.0));
                        return_either(to, front, n.into(), neg(n));
                    });
                }
            }
            "reflect" => {
                for (available, ty) in floats(always) {
                    self.value(available, ty, [(ty, "I"), (ty, "N")], |_, [i, n]| {
                        sub(i, mul(number(ty, 2.0), mul(dot(n, i), n)))
                    });
                }
            }
            "refract" => {
                for (available, ty) in floats(always) {
                    let parameters = [(ty, "I"), (ty, "N"), (ty.base_type(), "eta")];
                    self.define(available, ty, parameters, |to, [i, n, eta]| {
                        refract(to, i, n, eta);
                    });
                }
            }
            "matrixCompMult" => {
                for (available, ty) in matrices(always) {
                    self.value(available, ty, [(ty, "x"), (ty, "y")], |to, [x, y]| {
                        let z = to.temp(ty);
                        for i in 0..ty.matrix_columns.into() {
                            to.set(column(z, i), mul(column(x, i), column(y, i)));
                        }
                        z.into()
                    });
                }
            }
            "outerProduct" => {
                for (available, ty) in matrices(v120) {
                    let parameters = [(ty.column_type(), "c"), (ty.row_type(), "r")];
                    self.value(available, ty, parameters, |to, [c, r]| {
                        let m = to.temp(ty);
                        for i in 0..ty.matrix_columns.into() {
                            to.set(column(m, i), mul(c, component(r, i)));
                        }
                        m.into()
                    });
                }
            }
            "transpose" => {
                for (available, ty) in matrices(v120) {
                    let (columns, rows) = (ty.matrix_columns.into(), ty.vector_elements.into());
                    let result = Type::instance(ty.base, columns, rows, 0, false);
                    self.value(available, result, [(ty, "m")], |to, [m]| {
                        let t = to.temp(result);
                        for i in 0..columns {
                            for j in 0..rows {
                                to.set_masked(column(t, j), element(m, i, j), 1 << i);
                            }
                        }
                        t.into()
                    });
                }
            }
            "determinant" => {
                for (available, ty) in squares(v120) {
                    self.value(available, ty.base_type(), [(ty, "m")], |to, [m]| {
                        determinant(to, m)
                    });
                }
            }
            "inverse" => {
                for (available, ty) in squares(v140_or_es3) {
                    self.value(available, ty, [(ty, "m")], |to, [m]| inverse(to, m));
                }
            }
            "lessThan" => self.compare(Op::Less, false, compared(false)),
            "lessThanEqual" => self.compare(Op::Gequal, true, compared(false)),
            "greaterThan" => self.compare(Op::Less, true, compared(false)),
            "greaterThanEqual" => self.compare(Op::Gequal, false, compared(false)),
            "equal" => self.compare(Op::Equal, false, compared(true)),
            "notEqual" => self.compare(Op::Nequal, false, compared(true)),
            "any" | "all" => {
                let all = name == "all";
                let op = if all { Op::AllEqual } else { Op::AnyNequal };
                for ty in &BVEC[1..] {
                    self.value(always, Type::BOOL, [(*ty, "v")], |_, [v]| {
                        binop(op, v, Constant::bools(all, ty.components()))
                    });
                }
            }
            "not" => self.unary(Op::LogicNot, types(&[(always, &BVEC[1..])])),
            "dFdx" => self.unary(Op::DFdx, types(&[(fs_oes_derivatives, &VEC)])),
            "dFdy" => self.unary(Op::DFdy, types(&[(fs_oes_derivatives, &VEC)])),
            "fwidth" => self.fwidth(fs_oes_derivatives, Op::DFdx, Op::DFdy),
            "dFdxCoarse" => {
                self.unary(Op::DFdxCoarse, types(&[(fs_derivative_control, &VEC)]));
            }
            "dFdyCoarse" => {
                self.unary(Op::DFdyCoarse, types(&[(fs_derivative_control, &VEC)]));
            }
            "fwidthCoarse" => self.fwidth(fs_derivative_control, Op::DFdxCoarse, Op::DFdyCoarse),
            "dFdxFine" => self.unary(Op::DFdxFine, types(&[(fs_derivative_control, &VEC)])),
            "dFdyFine" => self.unary(Op::DFdyFine, types(&[(fs_derivative_control, &VEC)])),
            "fwidthFine" => self.fwidth(fs_derivative_control, Op::DFdxFine, Op::DFdyFine),
            "noise1" => self.convert(Op::Noise, v110, VEC, [Type::FLOAT; 4]),
            "noise2" | "noise3" | "noise4" => {
                let components = u32::from(name.as_bytes()[5] - b'0');
                for ty in VEC {
                    let result = VEC[components as usize - 1];
                    self.value(v110, result, [(ty, "p")], |to, [p]| {
                        noise(to, p, components)
                    });
                }
            }
            "bitfieldExtract" => {
                for (available, ty) in ints() {
                    let parameters = [(ty, "value"), (Type::INT, "offset"), (Type::INT, "bits")];
                    self.value(available, ty, parameters, |_, [value, offset, bits]| {
                        let [offset, bits] = [offset, bits].map(|v| places(ty, v));
                        bitfield_extract(value, offset, bits)
                    });
                }
            }
            "bitfieldInsert" => {
                for (available, ty) in ints() {
                    let parameters = [
                        (ty, "base"),
                        (ty, "insert"),
                        (Type::INT, "offset"),
                        (Type::INT, "bits"),
                    ];
                    self.value(
                        available,
                        ty,
                        parameters,
                        |_, [base, insert, offset, bits]| {
                            let [offset, bits] = [offset, bits].map(|v| places(ty, v));
                            bitfield_insert(base, insert, offset, bits)
                        },
                    );
                }
            }
            "bitfieldReverse" => self.unary(Op::BitfieldReverse, ints()),
            "bitCount" | "findLSB" | "findMSB" => {
                let op = match name {
                    "bitCount" => Op::BitCount,
                    "findLSB" => Op::FindLsb,
                    _ => Op::FindMsb,
                };
                self.convert(op, gpu_shader5, IVEC, IVEC);
                self.convert(op, gpu_shader5, UVEC, IVEC);
            }
            "fma" => {
                for (available, ty) in floats(gpu_shader5_es) {
                    let parameters = [(ty, "a"), (ty, "b"), (ty, "c")];
                    self.value(available, ty, parameters, |_, [a, b, c]| fma(a, b, c));
                }
            }
            "ldexp" => {
                for (available, ty) in floats(gpu_shader5) {
                    let parameters = [(ty, "x"), (sized(IVEC, ty), "y")];
                    self.value(available, ty, parameters, |_, [x, y]| {
                        binop(Op::Ldexp, x, y)
                    });
                }
            }
            "frexp" => {
                for (available, ty) in floats(gpu_shader5) {
                    let parameters = [(ty, "x"), (sized(IVEC, ty), "out exp")];
                    self.value(available, ty, parameters, |to, [x, exponent]| {
                        if !ty.is_double() {
                            return frexp(to, x, exponent);
                        }
                        to.set(exponent, unop(Op::FrexpExp, x));
                        unop(Op::FrexpSig, x)
                    });
                }
            }
            "uaddCarry" => {
                for ty in UVEC {
                    let parameters = [(ty, "x"), (ty, "y"), (ty, "out carry")];
                    self.value(gpu_shader5, ty, parameters, |to, [x, y, out]| {
                        to.set(out, carry(x, y));
                        add(x, y)
                    });
                }
            }
            "usubBorrow" => {
                for ty in UVEC {
                    let parameters = [(ty, "x"), (ty, "y"), (ty, "out borrow")];
                    self.value(gpu_shader5, ty, parameters, |to, [x, y, out]| {
                        to.set(out, borrow(x, y));
                        sub(x, y)
                    });
                }
            }
            "imulExtended" | "umulExtended" => {
                for ty in if name == "imulExtended" { IVEC } else { UVEC } {
                    let parameters = [(ty, "x"), (ty, "y"), (ty, "out msb"), (ty, "out lsb")];
                    self.define(
                        gpu_shader5,
                        Type::VOID,
                        parameters,
                        |to, [x, y, msb, lsb]| {
                            to.set(msb, imul_high(x, y));
                            to.set(lsb, mul(x, y));
                        },
                    );
                }
            }
            "interpolateAtCentroid" => {
                for ty in VEC {
                    let sig = self.value(fs_interpolate_at, ty, [(ty, "interpolant")], |_, [x]| {
                        interpolate_at_centroid(x)
                    });
                    self.first_is_input(sig);
                }
            }
            "interpolateAtOffset" => {
                for ty in VEC {
                    let parameters = [(ty, "interpolant"), (Type::VEC2, "offset")];
                    let sig = self.value(fs_interpolate_at, ty, parameters, |_, [x, offset]| {
                        interpolate_at_offset(x, offset)
                    });
                    self.first_is_input(sig);
                }
            }
            "interpolateAtSample" => {
                for ty in VEC {
                    let parameters = [(ty, "interpolant"), (Type::INT, "sample_num")];
                    let sig = self.value(fs_interpolate_at, ty, parameters, |_, [x, sample]| {
                        interpolate_at_sample(x, sample)
                    });
                    self.first_is_input(sig);
                }
            }
            "min3" => self.min_max3(|x, y, z| min2(x, min2(y, z))),
            "max3" => self.min_max3(|x, y, z| max2(x, max2(y, z))),
            "mid3" => self.min_max3(|x, y, z| max2(min2(x, y), max2(min2(x, z), min2(y, z)))),
            _ => return false,
        }
        true
    }

    /// Lets only inputs of the shader be the first argument.
    fn first_is_input(&mut self, sig: uam_ir::SigId) {
        let parameter = self.ir[sig].parameters[0];
        self.ir[parameter].data.must_be_shader_input = true;
    }
}

/// The offset or the number of bits of a bit field, for each component of a value.
fn places(ty: Type, value: Deref) -> Rvalue {
    let value = if ty.base == BaseType::Uint {
        i2u(value)
    } else {
        value.into()
    };
    repeated(value, ty.vector_elements.into())
}
