// SPDX-License-Identifier: MIT
// Copyright (C) 2014 Intel Corporation

use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Constant, Expr, Ir, Op, Rvalue};
use uam_types::BaseType;

/// Removes parts of nested `min` and `max` that cannot change the result.
pub fn do_minmax_prune(ir: &mut Ir) -> bool {
    let mut v = MinMax { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct MinMax {
    progress: bool,
}

impl VisitorMut for MinMax {
    const REPLACE: Replace = Replace::Enter;

    fn replace(&mut self, _: &mut Ir, value: &mut Rvalue, _: At) {
        let ty = value.ty();
        let Some(e) = min_or_max(value) else {
            return;
        };
        if let Some(new) = self.prune(e, Range::default()) {
            *value = if ty.is_vector() && new.ty().is_scalar() {
                Rvalue::swizzle(new, [0; 4], ty.vector_elements.into())
            } else {
                new
            };
            self.progress = true;
        }
    }
}

fn min_or_max(value: &mut Rvalue) -> Option<&mut Expr> {
    match value {
        Rvalue::Expr(e) if matches!(e.op, Op::Min | Op::Max) => Some(e),
        _ => None,
    }
}

/// How the components of a constant compare to the ones of another one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Less,
    LessOrEqual,
    Equal,
    GreaterOrEqual,
    Greater,
    Mixed,
}

/// The original does not know 64-bit integers here. What it does with them depends on the compiler
/// that built it: some versions compare the bits as doubles, so `clamp(x, 3L, 5L)` becomes 5.
#[doc(alias = "compare_components")]
fn compare_component(a: &Constant, i: usize, b: &Constant, j: usize) -> std::cmp::Ordering {
    let order = match a.ty.base {
        BaseType::Float => a.f32(i).partial_cmp(&b.f32(j)),
        BaseType::Double => a.f64(i).partial_cmp(&b.f64(j)),
        BaseType::Int => Some(a.i32(i).cmp(&b.i32(j))),
        BaseType::Int64 => Some(a.i64(i).cmp(&b.i64(j))),
        _ => Some(a.u64(i).cmp(&b.u64(j))),
    };
    order.unwrap_or(std::cmp::Ordering::Equal)
}

#[doc(alias = "compare_components")]
fn compare(a: &Constant, b: &Constant) -> Order {
    let index = |c: &Constant, i: usize| if c.ty.is_scalar() { 0 } else { i };
    let components = a.ty.components().max(b.ty.components()) as usize;
    let has =
        |order| (0..components).any(|i| compare_component(a, index(a, i), b, index(b, i)) == order);
    let equal = has(std::cmp::Ordering::Equal);
    match (
        has(std::cmp::Ordering::Less),
        has(std::cmp::Ordering::Greater),
    ) {
        (true, true) => Order::Mixed,
        (true, false) if equal => Order::LessOrEqual,
        (false, true) if equal => Order::GreaterOrEqual,
        (false, false) if equal => Order::Equal,
        (true, false) => Order::Less,
        _ => Order::Greater,
    }
}

/// Like the original, this looks behind the first component of a scalar, where it finds zeros.
fn combine_constant(is_min: bool, a: &Constant, b: &Constant) -> Constant {
    let mut c = a.clone();
    let wanted = if is_min {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Greater
    };
    for i in 0..c.ty.components() as usize {
        if compare_component(b, i, &c, i) == wanted {
            c.values[i] = b.values[i];
        }
    }
    c
}

fn smaller_constant(a: Constant, b: Constant) -> Constant {
    match compare(&a, &b) {
        Order::Mixed => combine_constant(true, &a, &b),
        order if order < Order::Equal => a,
        _ => b,
    }
}

fn larger_constant(a: Constant, b: Constant) -> Constant {
    match compare(&a, &b) {
        Order::Mixed => combine_constant(false, &a, &b),
        order if order < Order::Equal => b,
        _ => a,
    }
}

/// The smallest and the largest value that something can have, as far as this is known.
#[derive(Clone, Default)]
struct Range {
    low: Option<Constant>,
    high: Option<Constant>,
}

impl Range {
    fn of(value: &Rvalue) -> Self {
        match value {
            Rvalue::Expr(e) if matches!(e.op, Op::Min | Op::Max) => Self::combine(
                Self::of(&e.operands[0]),
                Self::of(&e.operands[1]),
                e.op == Op::Min,
            ),
            Rvalue::Constant(c) => Self {
                low: Some((**c).clone()),
                high: Some((**c).clone()),
            },
            _ => Self::default(),
        }
    }

    #[doc(alias = "combine_range")]
    fn combine(a: Self, b: Self, is_min: bool) -> Self {
        let pick = if is_min {
            smaller_constant
        } else {
            larger_constant
        };
        Self {
            low: match (a.low, b.low) {
                (Some(a), Some(b)) => Some(pick(a, b)),
                (a, b) => a.or(b).filter(|_| !is_min),
            },
            high: match (a.high, b.high) {
                (Some(a), Some(b)) => Some(pick(a, b)),
                (a, b) => a.or(b).filter(|_| is_min),
            },
        }
    }

    #[doc(alias = "range_intersection")]
    fn intersection(self, other: Self) -> Self {
        Self {
            low: match (self.low, other.low) {
                (Some(a), Some(b)) => Some(larger_constant(a, b)),
                (a, b) => a.or(b),
            },
            high: match (self.high, other.high) {
                (Some(a), Some(b)) => Some(smaller_constant(a, b)),
                (a, b) => a.or(b),
            },
        }
    }
}

impl MinMax {
    /// Changes operands of a `min` or `max`. Returns a value if that has to take its place.
    #[doc(alias = "prune_expression")]
    fn prune(&mut self, e: &mut Expr, base: Range) -> Option<Rvalue> {
        let is_min = e.op == Op::Min;
        let mut limits = [0, 1].map(|i| Range::of(&e.operands[i]));
        for i in 0..2 {
            let mut redundant = false;
            let mut order = Order::Less;
            let other = &limits[1 - i];
            if is_min {
                if let (Some(low), Some(high)) = (&limits[i].low, &other.high) {
                    order = compare(low, high);
                    redundant = order >= Order::Equal && order != Order::Mixed;
                }
                if !redundant && let (Some(low), Some(high)) = (&limits[i].low, &base.high) {
                    order = compare(low, high);
                    redundant = order > Order::Equal && order != Order::Mixed;
                }
            } else {
                if let (Some(high), Some(low)) = (&limits[i].high, &other.low) {
                    order = compare(high, low);
                    redundant = order <= Order::Equal;
                }
                if !redundant && let (Some(high), Some(low)) = (&limits[i].high, &base.low) {
                    order = compare(high, low);
                    redundant = order < Order::Equal;
                }
            }
            if redundant {
                self.progress = true;
                let mut other = std::mem::replace(&mut e.operands[1 - i], Rvalue::Error);
                let new = min_or_max(&mut other).and_then(|e| self.prune(e, base));
                return Some(new.unwrap_or(other));
            }
            if order == Order::Mixed
                && let Some(c) = combine_operands(e)
            {
                return Some(c);
            }
        }
        for i in 0..2 {
            let Some(operand) = min_or_max(&mut e.operands[i]) else {
                continue;
            };
            if is_min {
                limits[1 - i].low = None;
            } else {
                limits[1 - i].high = None;
            }
            let base = limits[1 - i].clone().intersection(base.clone());
            if let Some(new) = self.prune(operand, base) {
                e.operands[i] = new;
            }
        }
        combine_operands(e)
    }
}

/// The value of a `min` or `max` of two constants.
fn combine_operands(e: &Expr) -> Option<Rvalue> {
    let (a, b) = (e.operands[0].as_constant()?, e.operands[1].as_constant()?);
    Some(combine_constant(e.op == Op::Min, a, b).into())
}
