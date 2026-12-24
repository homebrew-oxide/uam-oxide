// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

use uam_ir::build::*;
use uam_ir::visit::{At, Flow, Replace, VisitorMut, replace_in_inst, visit_list_mut};
use uam_ir::{Constant, Expr, Inst, Ir, NodeId, Op, Rvalue};

/// Uses the rules of arithmetic and logic to make operations simpler.
pub fn do_algebraic(ir: &mut Ir) -> bool {
    let mut v = Algebraic { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct Algebraic {
    progress: bool,
}

impl VisitorMut for Algebraic {
    const REPLACE: Replace = Replace::Leave;

    fn enter(&mut self, ir: &mut Ir, _: NodeId, inst: &mut Inst) -> Flow {
        match inst {
            Inst::Assign(assign) => match assign.lhs.variable_referenced() {
                Some(var) if ir[var].data.invariant || ir[var].data.precise => Flow::Skip,
                _ => Flow::Continue,
            },
            _ => Flow::Continue,
        }
    }

    fn leave(&mut self, ir: &mut Ir, node: NodeId, inst: &mut Inst) -> Flow {
        replace_in_inst(self, ir, node, inst);
        Flow::Continue
    }

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        if let Some(new) = self.simplify(ir, at.node, e) {
            *value = if e.ty.is_vector() && new.ty().is_scalar() {
                Rvalue::swizzle(new, [0; 4], e.ty.vector_elements.into())
            } else {
                new
            };
            self.progress = true;
        }
    }
}

fn is_op(value: &Rvalue, op: Op) -> bool {
    value.as_expr().is_some_and(|e| e.op == op)
}

fn take(value: &mut Rvalue) -> Rvalue {
    std::mem::replace(value, Rvalue::Error)
}

/// Takes an operand out of an operation that is not used anymore.
fn operand(value: &mut Rvalue, i: usize) -> Rvalue {
    match value {
        Rvalue::Expr(e) => take(&mut e.operands[i]),
        _ => Rvalue::Error,
    }
}

/// The type of an operation with a scalar and a vector is the one of the vector.
fn update_type(e: &mut Expr) {
    let first = e.operands[0].ty();
    e.ty = if first.is_vector() {
        first
    } else {
        e.operands[1].ty()
    };
}

/// Moves a constant operand of an operation down to another constant below the other operand, where
/// both can be folded. What stood there takes its place.
#[doc(alias = "reassociate_constant")]
fn reassociate(ir: &Ir, op: Op, constant: &mut Rvalue, other: &mut Rvalue) -> bool {
    let Rvalue::Expr(e) = other else {
        return false;
    };
    if e.op != op || e.operands.iter().any(|o| o.ty().is_matrix()) {
        return false;
    }
    let is_constant = [0, 1].map(|i| e.operands[i].evaluate(ir).is_some());
    let done = match is_constant {
        [true, true] => return false,
        [true, false] => {
            std::mem::swap(constant, &mut e.operands[1]);
            true
        }
        [false, true] => {
            std::mem::swap(constant, &mut e.operands[0]);
            true
        }
        [false, false] => e
            .operands
            .iter_mut()
            .any(|operand| reassociate(ir, op, constant, operand)),
    };
    if done {
        update_type(e);
    }
    done
}

/// `a * (b + -x) + x` is `lrp(x, b, a)`.
fn lrp_of_add(e: &Expr, mul_pos: usize) -> Option<Rvalue> {
    let product = e.operands[mul_pos].as_expr().filter(|p| p.op == Op::Mul)?;
    let x = &e.operands[1 - mul_pos];
    for add_pos in 0..2 {
        let Some(sum) = product.operands[add_pos].as_expr() else {
            continue;
        };
        if sum.op != Op::Add {
            continue;
        }
        for neg_pos in 0..2 {
            let y = &sum.operands[1 - neg_pos];
            let a = &product.operands[1 - add_pos];
            if let Rvalue::Expr(neg) = &sum.operands[neg_pos]
                && neg.op == Op::Neg
                && neg.operands[0].equals(x, false)
                && x.ty() == y.ty()
                && x.ty() == a.ty()
            {
                return Some(lrp(x.clone(), y.clone(), a.clone()));
            }
        }
    }
    None
}

/// `sign(x) * floor(abs(x) + 0.5)` is `trunc(x + sign(x) * 0.5)`.
fn round_to_trunc(e: &Expr) -> Option<Rvalue> {
    for i in 0..2 {
        let (sign, floor) = (&e.operands[i], &e.operands[1 - i]);
        if !is_op(sign, Op::Sign) || !is_op(floor, Op::Floor) {
            continue;
        }
        let Some(sum) = floor
            .as_expr()
            .and_then(|floor| floor.operands[0].as_expr())
        else {
            continue;
        };
        if sum.op != Op::Add {
            continue;
        }
        for j in 0..2 {
            let (Some(x), Some(sign_x)) = (sum.operands[j].as_expr(), sign.as_expr()) else {
                continue;
            };
            let half = &sum.operands[1 - j];
            if x.op == Op::Abs
                && half.as_constant().is_some_and(|c| c.is_value(0.5, 0))
                && x.operands[0].equals(&sign_x.operands[0], false)
            {
                let product = mul(sign.clone(), half.clone());
                return Some(trunc(add(x.operands[0].clone(), product)));
            }
        }
    }
    None
}

/// `min(max(x, 0), 1)` and similar operations are `saturate`.
fn to_saturate(e: &mut Expr, constants: &[Option<Constant>]) -> Option<Rvalue> {
    let is_min = e.op == Op::Min;
    let other = if is_min { Op::Max } else { Op::Min };
    let all = |c: &Constant, test: fn(f32) -> bool| {
        (c.ty.is_scalar() || c.ty.is_vector())
            && (0..c.ty.vector_elements.into()).all(|i| test(c.to_f32(i)))
    };
    for i in 0..2 {
        let Some(outer) = &constants[1 - i] else {
            continue;
        };
        let Rvalue::Expr(inner) = &mut e.operands[i] else {
            continue;
        };
        if inner.op != other {
            continue;
        }
        if inner.operands.iter().all(|o| o.as_constant().is_none()) {
            break;
        }
        for j in 0..2 {
            let Some(constant) = inner.operands[1 - j].as_constant().cloned() else {
                continue;
            };
            // The bounds below and above in the order of the operations.
            let (low, high) = if is_min {
                (&constant, outer)
            } else {
                (outer, &constant)
            };
            let bound = if low.is_zero() && high.is_one() {
                None
            } else if low.is_zero() && all(high, |c| c < 1.0) {
                Some((Op::Min, high.clone()))
            } else if high.is_one() && all(low, |c| c > 0.0) {
                Some((Op::Max, low.clone()))
            } else {
                continue;
            };
            let x = take(&mut inner.operands[j]);
            return Some(saturate(match bound {
                None => x,
                Some((op, bound)) => binop(op, x, bound),
            }));
        }
    }
    None
}

impl Algebraic {
    /// Returns what takes the place of an operation. If the operation stays, its operands may
    /// have changed.
    #[doc(alias = "handle_expression")]
    fn simplify(&mut self, ir: &mut Ir, node: NodeId, e: &mut Expr) -> Option<Rvalue> {
        if e.op == Op::Vector {
            return None;
        }
        if e.op == Op::Mul
            && e.operands[0].ty().is_matrix()
            && e.operands[1].ty().is_vector()
            && let Rvalue::Expr(product) = &mut e.operands[0]
            && product.op == Op::Mul
            && product.operands.iter().all(|o| o.ty().is_matrix())
        {
            let [a, b] = [0, 1].map(|i| take(&mut product.operands[i]));
            return Some(mul(a, mul(b, take(&mut e.operands[1]))));
        }
        if e.operands.iter().any(|o| o.ty().is_matrix()) {
            return None;
        }
        let constants: Vec<_> = e.operands.iter().map(|o| o.evaluate(ir)).collect();
        let is = |i: usize, test: fn(&Constant) -> bool| constants[i].as_ref().is_some_and(test);
        let zero = |i| is(i, Constant::is_zero);
        let one = |i| is(i, Constant::is_one);
        let negative_one = |i| is(i, Constant::is_negative_one);
        let [is_expr_0, is_expr_1] = [0, 1].map(|i| {
            move |e: &Expr, op: Op| e.operands.get(i).is_some_and(|o: &Rvalue| is_op(o, op))
        });

        match e.op {
            Op::BitNot | Op::Neg if is_expr_0(e, e.op) => Some(operand(&mut e.operands[0], 0)),
            Op::Abs if is_expr_0(e, Op::Abs) || is_expr_0(e, Op::Neg) => {
                Some(abs(operand(&mut e.operands[0], 0)))
            }
            Op::Exp if is_expr_0(e, Op::Log) => Some(operand(&mut e.operands[0], 0)),
            Op::Log if is_expr_0(e, Op::Exp) => Some(operand(&mut e.operands[0], 0)),
            Op::Exp2 if is_expr_0(e, Op::Log2) => Some(operand(&mut e.operands[0], 0)),
            Op::Log2 if is_expr_0(e, Op::Exp2) => Some(operand(&mut e.operands[0], 0)),
            Op::Exp2 if is_expr_0(e, Op::Mul) => {
                let ty = e.ty;
                let Rvalue::Expr(product) = &mut e.operands[0] else {
                    return None;
                };
                let i = (0..2).find(|&i| is_op(&product.operands[i], Op::Log2))?;
                let base = operand(&mut product.operands[i], 0);
                let exponent = take(&mut product.operands[1 - i]);
                Some(Rvalue::expr(Op::Pow, ty, vec![base, exponent]))
            }
            Op::F2i | Op::F2u if is_expr_0(e, Op::Trunc) => {
                let value = operand(&mut e.operands[0], 0);
                Some(Rvalue::expr(e.op, e.ty, vec![value]))
            }
            Op::LogicNot => {
                let Rvalue::Expr(inner) = &mut e.operands[0] else {
                    return None;
                };
                let op = match inner.op {
                    Op::Less => Op::Gequal,
                    Op::Gequal => Op::Less,
                    Op::Equal => Op::Nequal,
                    Op::Nequal => Op::Equal,
                    Op::AllEqual => Op::AnyNequal,
                    Op::AnyNequal => Op::AllEqual,
                    _ => return None,
                };
                Some(Rvalue::expr(op, e.ty, std::mem::take(&mut inner.operands)))
            }
            Op::Saturate => {
                let Rvalue::Expr(sum) = &mut e.operands[0] else {
                    return None;
                };
                let both = sum.op == Op::Add && sum.operands.iter().all(|o| is_op(o, Op::B2f));
                both.then(|| {
                    let [a, b] = [0, 1].map(|i| operand(&mut sum.operands[i], 0));
                    b2f(logic_or(a, b))
                })
            }
            Op::UnpackUint2x32 => inverse(e, Op::PackUint2x32),
            Op::PackUint2x32 => inverse(e, Op::UnpackUint2x32),
            Op::UnpackInt2x32 => inverse(e, Op::PackInt2x32),
            Op::PackInt2x32 => inverse(e, Op::UnpackInt2x32),
            Op::UnpackDouble2x32 => inverse(e, Op::PackDouble2x32),
            Op::PackDouble2x32 => inverse(e, Op::UnpackDouble2x32),

            Op::Add => {
                if zero(0) {
                    return Some(take(&mut e.operands[1]));
                }
                if zero(1) {
                    return Some(take(&mut e.operands[0]));
                }
                let moved = self.reassociate_operands(ir, e, &constants);
                // What came up from below is not looked at.
                (0..2)
                    .filter(|&i| moved != Some(i))
                    .find_map(|i| lrp_of_add(e, i))
            }
            Op::Sub if zero(0) => Some(neg(take(&mut e.operands[1]))),
            Op::Sub if zero(1) => Some(take(&mut e.operands[0])),
            Op::Mul => {
                if one(0) {
                    return Some(take(&mut e.operands[1]));
                }
                if one(1) {
                    return Some(take(&mut e.operands[0]));
                }
                if zero(0) || zero(1) {
                    return Some(Constant::zero(e.ty).into());
                }
                if negative_one(0) {
                    return Some(neg(take(&mut e.operands[1])));
                }
                if negative_one(1) {
                    return Some(neg(take(&mut e.operands[0])));
                }
                if is_expr_0(e, Op::B2f) && is_expr_1(e, Op::B2f) {
                    let [a, b] = [0, 1].map(|i| operand(&mut e.operands[i], 0));
                    return Some(b2f(logic_and(a, b)));
                }
                self.reassociate_operands(ir, e, &constants);
                round_to_trunc(e)
            }
            Op::Div if one(0) && (e.ty.is_float() || e.ty.is_double()) => {
                Some(rcp(take(&mut e.operands[1])))
            }
            Op::Div if one(1) => Some(take(&mut e.operands[0])),
            Op::Dot if zero(0) || zero(1) => Some(Constant::zero(e.ty).into()),
            Op::Less | Op::Gequal | Op::Equal | Op::Nequal => {
                let i = (0..2).find(|&i| {
                    zero(1 - i)
                        && e.operands[i].as_expr().is_some_and(|sum| {
                            sum.op == Op::Add && sum.operands[0].ty() == sum.operands[1].ty()
                        })
                })?;
                let [a, b] = [0, 1].map(|j| operand(&mut e.operands[i], j));
                Some(if i == 1 {
                    binop(e.op, neg(a), b)
                } else {
                    binop(e.op, a, neg(b))
                })
            }
            Op::AllEqual | Op::AnyNequal if e.operands.iter().all(|o| o.ty().is_scalar()) => {
                let op = if e.op == Op::AllEqual {
                    Op::Equal
                } else {
                    Op::Nequal
                };
                let [a, b] = [0, 1].map(|i| take(&mut e.operands[i]));
                Some(binop(op, a, b))
            }
            Op::Rshift | Op::Lshift if zero(0) || zero(1) => Some(take(&mut e.operands[0])),
            Op::LogicAnd => {
                if one(0) {
                    Some(take(&mut e.operands[1]))
                } else if one(1) {
                    Some(take(&mut e.operands[0]))
                } else if zero(0) || zero(1) {
                    Some(Constant::zero(e.ty).into())
                } else if is_expr_0(e, Op::LogicNot) && is_expr_1(e, Op::LogicNot) {
                    let [a, b] = [0, 1].map(|i| operand(&mut e.operands[i], 0));
                    Some(logic_not(logic_or(a, b)))
                } else {
                    same_operand(e)
                }
            }
            Op::LogicXor => {
                if zero(0) {
                    Some(take(&mut e.operands[1]))
                } else if zero(1) {
                    Some(take(&mut e.operands[0]))
                } else if one(0) {
                    Some(logic_not(take(&mut e.operands[1])))
                } else if one(1) {
                    Some(logic_not(take(&mut e.operands[0])))
                } else {
                    same_operand(e).map(|_| Constant::zero(e.ty).into())
                }
            }
            Op::LogicOr => {
                if zero(0) {
                    Some(take(&mut e.operands[1]))
                } else if zero(1) {
                    Some(take(&mut e.operands[0]))
                } else if one(0) || one(1) {
                    Some(Constant::new(e.ty, [1; 16]).into())
                } else if is_expr_0(e, Op::LogicNot) && is_expr_1(e, Op::LogicNot) {
                    let [a, b] = [0, 1].map(|i| operand(&mut e.operands[i], 0));
                    Some(logic_not(logic_and(a, b)))
                } else {
                    same_operand(e)
                }
            }
            Op::Pow => {
                let two = |i| is(i, |c| c.is_value(2.0, 2));
                let four = |i| is(i, |c| c.is_value(4.0, 4));
                if one(0) {
                    return constants[0].clone().map(Rvalue::from);
                }
                if one(1) {
                    return Some(take(&mut e.operands[0]));
                }
                if two(0) {
                    return Some(unop(Op::Exp2, take(&mut e.operands[1])));
                }
                if !two(1) && !four(1) {
                    return None;
                }
                let mut to = Emitter::before(ir, node);
                let x = to.temp(e.operands[1].ty());
                to.set(x, take(&mut e.operands[0]));
                if two(1) {
                    return Some(mul(x, x));
                }
                let squared = to.temp(x.ty);
                to.set(squared, mul(x, x));
                Some(mul(squared, squared))
            }
            Op::Min | Op::Max if e.ty.is_float() => to_saturate(e, &constants),
            Op::Rcp => {
                let Rvalue::Expr(inner) = &mut e.operands[0] else {
                    return None;
                };
                let op = inner.op;
                let value = &mut inner.operands[0];
                match op {
                    Op::Rcp => Some(take(value)),
                    Op::Exp2 | Op::Exp => Some(Rvalue::expr(op, e.ty, vec![neg(take(value))])),
                    Op::Rsq => Some(sqrt(take(value))),
                    Op::Sqrt => Some(rsq(take(value))),
                    _ => None,
                }
            }
            Op::Fma => {
                if zero(0) || zero(1) {
                    return Some(take(&mut e.operands[2]));
                }
                let (first, second, op) = if zero(2) {
                    (0, 1, Op::Mul)
                } else if one(0) {
                    (1, 2, Op::Add)
                } else if one(1) {
                    (0, 2, Op::Add)
                } else {
                    return None;
                };
                let [a, b] = [first, second].map(|i| take(&mut e.operands[i]));
                Some(binop(op, a, b))
            }
            Op::Lrp => {
                if zero(2) {
                    return Some(take(&mut e.operands[0]));
                }
                if one(2) {
                    return Some(take(&mut e.operands[1]));
                }
                if let Some(same) = same_operand(e) {
                    return Some(same);
                }
                if zero(0) {
                    let [y, a] = [1, 2].map(|i| take(&mut e.operands[i]));
                    return Some(mul(y, a));
                }
                if !zero(1) {
                    return None;
                }
                let [x, a] = [0, 2].map(|i| take(&mut e.operands[i]));
                let count = a.ty().vector_elements.into();
                let one = if e.ty.is_double() {
                    Constant::doubles(1.0, count)
                } else {
                    Constant::floats(1.0, count)
                };
                Some(mul(x, add(one, neg(a))))
            }
            Op::Csel if one(0) => Some(take(&mut e.operands[1])),
            Op::Csel if zero(0) => Some(take(&mut e.operands[2])),
            Op::InterpolateAtCentroid | Op::InterpolateAtOffset | Op::InterpolateAtSample
                if constants[0].is_some() =>
            {
                Some(take(&mut e.operands[0]))
            }
            _ => None,
        }
    }

    /// Returns the number of the operand that was moved down.
    fn reassociate_operands(
        &mut self,
        ir: &Ir,
        e: &mut Expr,
        constants: &[Option<Constant>],
    ) -> Option<usize> {
        let i = match constants {
            [Some(_), None] => 0,
            [None, Some(_)] => 1,
            _ => return None,
        };
        let mut constant = take(&mut e.operands[i]);
        let done = reassociate(ir, e.op, &mut constant, &mut e.operands[1 - i]);
        e.operands[i] = constant;
        self.progress |= done;
        done.then_some(i)
    }
}

/// The first operand if the second one is the same.
fn same_operand(e: &mut Expr) -> Option<Rvalue> {
    e.operands[0]
        .equals(&e.operands[1], false)
        .then(|| take(&mut e.operands[0]))
}

/// The operand of the inverse operation, for example of a pack in an unpack.
#[doc(alias = "HANDLE_PACK_UNPACK_INVERSE")]
fn inverse(e: &mut Expr, op: Op) -> Option<Rvalue> {
    is_op(&e.operands[0], op).then(|| operand(&mut e.operands[0], 0))
}
