// SPDX-License-Identifier: MIT

use uam_ast::{Expr, ExprKind, Op};

/// The value of an expression of integers, or its bits if it has no sign. The parser needs the
/// number of a transform feedback buffer before there is an IR that could evaluate it.
pub fn evaluate(expr: &Expr) -> Option<i32> {
    number(expr).map(|(bits, _)| bits)
}

/// The bits and whether they have no sign.
fn number(expr: &Expr) -> Option<(i32, bool)> {
    match &expr.kind {
        ExprKind::Int(value) => Some((*value, false)),
        ExprKind::Uint(value) => Some((*value as i32, true)),
        ExprKind::Op(op, operands) => match operands.as_slice() {
            [a] => {
                let (a, unsigned) = number(a)?;
                Some((unary(*op, a)?, unsigned))
            }
            [a, b] => {
                let ((a, a_unsigned), (b, b_unsigned)) = (number(a)?, number(b)?);
                let is_shift = matches!(op, Op::LeftShift | Op::RightShift);
                let unsigned = a_unsigned || (b_unsigned && !is_shift);
                Some((binary(*op, a, b, unsigned)?, unsigned))
            }
            _ => None,
        },
        _ => None,
    }
}

fn unary(op: Op, a: i32) -> Option<i32> {
    match op {
        Op::Plus => Some(a),
        Op::Neg => Some(a.wrapping_neg()),
        Op::BitNot => Some(!a),
        _ => None,
    }
}

fn binary(op: Op, a: i32, b: i32, unsigned: bool) -> Option<i32> {
    Some(match op {
        Op::Add => a.wrapping_add(b),
        Op::Sub => a.wrapping_sub(b),
        Op::Mul => a.wrapping_mul(b),
        // The original has 0 for a division by 0.
        Op::Div | Op::Mod if b == 0 => 0,
        Op::Div if unsigned => (a as u32 / b as u32) as i32,
        Op::Div => a.wrapping_div(b),
        Op::Mod if unsigned => (a as u32 % b as u32) as i32,
        Op::Mod => a.wrapping_rem(b),
        Op::BitAnd => a & b,
        Op::BitOr => a | b,
        Op::BitXor => a ^ b,
        Op::LeftShift => a.wrapping_shl(b as u32),
        Op::RightShift if unsigned => (a as u32).wrapping_shr(b as u32) as i32,
        Op::RightShift => a.wrapping_shr(b as u32),
        _ => return None,
    })
}
