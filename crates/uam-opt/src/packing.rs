// SPDX-License-Identifier: MIT
// Copyright (C) 2012 Intel Corporation

use uam_ir::build::*;
use uam_ir::visit::{At, Replace, VisitorMut, visit_list_mut};
use uam_ir::{Ir, Op, Rvalue};
use uam_types::Type;

/// Replaces the functions that pack numbers from 0 to 1 or from -1 to 1 into integers.
///
/// The original can also do this for half floats, which the target has instructions for.
pub fn lower_packing_builtins(ir: &mut Ir) -> bool {
    let mut v = LowerPacking { progress: false };
    let body = ir.body;
    visit_list_mut(&mut v, ir, body);
    v.progress
}

struct LowerPacking {
    progress: bool,
}

fn component(value: impl Into<Rvalue>, i: u32) -> Rvalue {
    Rvalue::swizzle(value, [i as u8, 0, 0, 0], 1)
}

/// Takes the lower bits of each component.
#[doc(alias = "pack_uvec2_to_uint")]
#[doc(alias = "pack_uvec4_to_uint")]
fn pack(to: &mut Emitter<'_>, value: Rvalue) -> Rvalue {
    let count = u32::from(value.ty().vector_elements);
    let bits = 32 / count;
    let all = to.temp(value.ty());
    to.set(all, value);
    let first = bit_and(component(all, 0), (1u32 << bits) - 1);
    (1..count).fold(first, |packed, i| {
        bitfield_insert(packed, component(all, i), i * bits, bits)
    })
}

#[doc(alias = "unpack_uint_to_uvec2")]
#[doc(alias = "unpack_uint_to_uvec4")]
fn unpack_unsigned(to: &mut Emitter<'_>, value: Rvalue, count: u32) -> Rvalue {
    let bits = 32 / count;
    let packed = to.temp(Type::UINT);
    to.set(packed, value);
    let result = to.temp(Type::uvec(count));
    to.set_masked(result, bit_and(packed, (1u32 << bits) - 1), 1);
    for i in 1..count - 1 {
        to.set_masked(result, bitfield_extract(packed, i * bits, bits), 1 << i);
    }
    let last = count - 1;
    to.set_masked(result, rshift(packed, last * bits), 1 << last);
    result.into()
}

#[doc(alias = "unpack_uint_to_ivec2")]
#[doc(alias = "unpack_uint_to_ivec4")]
fn unpack_signed(to: &mut Emitter<'_>, value: Rvalue, count: u32) -> Rvalue {
    let bits = 32 / count as i32;
    let packed = to.temp(Type::INT);
    to.set(packed, u2i(value));
    let result = to.temp(Type::ivec(count));
    for i in 0..count {
        let part = bitfield_extract(packed, i as i32 * bits, bits);
        to.set_masked(result, part, 1 << i);
    }
    result.into()
}

impl VisitorMut for LowerPacking {
    const REPLACE: Replace = Replace::Leave;

    fn replace(&mut self, ir: &mut Ir, value: &mut Rvalue, at: At) {
        let Rvalue::Expr(e) = value else {
            return;
        };
        let count = match e.op {
            Op::PackSnorm2x16 | Op::PackUnorm2x16 | Op::UnpackSnorm2x16 | Op::UnpackUnorm2x16 => 2,
            Op::PackSnorm4x8 | Op::PackUnorm4x8 | Op::UnpackSnorm4x8 | Op::UnpackUnorm4x8 => 4,
            _ => return,
        };
        let unsigned_max: f32 = if count == 2 { 65535.0 } else { 255.0 };
        let signed_max: f32 = if count == 2 { 32767.0 } else { 127.0 };
        let operand = std::mem::replace(&mut e.operands[0], Rvalue::Error);
        let mut to = Emitter::before(ir, at.node);
        *value = match e.op {
            Op::PackSnorm2x16 | Op::PackSnorm4x8 => {
                let number = mul(clamp(operand, -1.0f32, 1.0f32), signed_max);
                pack(&mut to, i2u(f2i(round_even(number))))
            }
            Op::PackUnorm2x16 | Op::PackUnorm4x8 => {
                let number = mul(saturate(operand), unsigned_max);
                pack(&mut to, f2u(round_even(number)))
            }
            Op::UnpackSnorm2x16 | Op::UnpackSnorm4x8 => {
                let numbers = i2f(unpack_signed(&mut to, operand, count));
                clamp(div(numbers, signed_max), -1.0f32, 1.0f32)
            }
            _ => {
                let numbers = u2f(unpack_unsigned(&mut to, operand, count));
                div(numbers, unsigned_max)
            }
        };
        self.progress = true;
    }
}
