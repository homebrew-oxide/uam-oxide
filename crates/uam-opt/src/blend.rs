// SPDX-License-Identifier: MIT
// Copyright © 2016 Intel Corporation

use uam_ir::build::*;
use uam_ir::{Constant, Declared, Deref, Inst, Ir, Op, Rvalue, StateSlot, VarId, VarMode};
use uam_types::Type;
use uam_types::slots::frag_result::{COLOR, DATA0};

use crate::lower_jumps::lower_main_returns;

/// The state of OpenGL that holds the mode: `STATE_INTERNAL`, `STATE_ADVANCED_BLENDING_MODE`.
const BLEND_MODE_STATE: [i16; 5] = [144, 160, 0, 0, 0];

/// Blends the first output of a fragment shader with what is in the framebuffer. `modes` has a bit
/// for each equation that the shader allows, and a hidden uniform chooses one of them.
pub fn lower_blend_equation_advanced(ir: &mut Ir, modes: u32) {
    let main = ir.iter(ir.body).find_map(|node| match ir[node] {
        Inst::Function(function) if ir[function].name == "main" => {
            let mut signatures = ir[function].signatures.iter();
            signatures.find(|&&sig| ir[sig].parameters.is_empty())
        }
        _ => None,
    });
    let Some(&main) = main.filter(|_| modes != 0) else {
        return;
    };
    lower_main_returns(ir);

    let framebuffer = ir.new_var(Type::VEC4, "__blend_fb_fetch", VarMode::ShaderOut);
    let data = &mut ir[framebuffer].data;
    data.location = DATA0;
    data.read_only = true;
    data.fb_fetch_output = true;
    data.how_declared = Declared::Hidden;
    let mode = ir.new_var(Type::UINT, "gl_AdvancedBlendModeMESA", VarMode::Uniform);
    ir[mode].data.how_declared = Declared::Hidden;
    ir[mode].state_slots.push(StateSlot {
        tokens: BLEND_MODE_STATE,
        swizzle: 0,
    });
    for var in [framebuffer, mode] {
        let declaration = ir.new_node(Inst::Variable(var));
        ir.push_head(ir.body, declaration);
    }

    let outputs = first_outputs(ir);
    let source = match outputs[0] {
        Some(var) if ir[var].ty.without_array().vector_elements == 4 => output(ir, var),
        _ => {
            let components = [0, 1, 2, 3].map(|i| match outputs[i] {
                Some(var) => {
                    let component = i as u8 - ir[var].data.location_frac;
                    Rvalue::swizzle(output(ir, var), [component, 0, 0, 0], 1)
                }
                None => Constant::from(if i < 3 { 0.0f32 } else { 1.0 }).into(),
            });
            Rvalue::expr(Op::Vector, Type::VEC4, components.into())
        }
    };

    let (mode, framebuffer) = (ir.deref(mode), ir.deref(framebuffer));
    let body = ir[main].body;
    let mut to = Emitter::end(ir, body);
    let result = blend(&mut to, mode, framebuffer, source, modes);
    for (i, var) in outputs.into_iter().enumerate() {
        if let Some(var) = var {
            let value = Rvalue::swizzle(result, [i as u8, 0, 0, 0], 1);
            to.set_masked(output(to.ir, var), value, 1 << i);
        }
    }
}

/// The variables that hold the components of the first output.
fn first_outputs(ir: &Ir) -> [Option<VarId>; 4] {
    let mut outputs = [None; 4];
    for node in ir.iter(ir.body) {
        let Inst::Variable(id) = ir[node] else {
            continue;
        };
        let var = &ir[id];
        if var.data.mode == VarMode::ShaderOut && [DATA0, COLOR].contains(&var.data.location) {
            let first = usize::from(var.data.location_frac);
            let count = usize::from(var.ty.without_array().vector_elements);
            outputs
                .iter_mut()
                .skip(first)
                .take(count)
                .for_each(|o| *o = Some(id));
        }
    }
    outputs
}

/// The variable, or its first element if it is an array.
#[doc(alias = "deref_output")]
fn output(ir: &Ir, var: VarId) -> Rvalue {
    let value = Rvalue::from(ir.deref(var));
    if value.ty().is_array() {
        Rvalue::index(value, 0)
    } else {
        value
    }
}

fn vec3(value: f32) -> Constant {
    Constant::floats(value, 3)
}

#[doc(alias = "blend_multiply")]
fn multiply(src: Deref, dst: Deref) -> Rvalue {
    mul(src, dst)
}

#[doc(alias = "blend_screen")]
fn screen(src: Deref, dst: Deref) -> Rvalue {
    sub(add(src, dst), mul(src, dst))
}

/// `2 * a * b` in the dark half and `1 - 2 * (1 - a) * (1 - b)` in the light one.
fn multiply_or_screen(chooser: Deref, src: Deref, dst: Deref) -> Rvalue {
    let dark = mul(vec3(2.0), mul(src, dst));
    let product = mul(sub(vec3(1.0), src), sub(vec3(1.0), dst));
    let light = sub(vec3(1.0), mul(vec3(2.0), product));
    csel(lequal(chooser, vec3(0.5)), dark, light)
}

#[doc(alias = "blend_overlay")]
fn overlay(src: Deref, dst: Deref) -> Rvalue {
    multiply_or_screen(dst, src, dst)
}

#[doc(alias = "blend_darken")]
fn darken(src: Deref, dst: Deref) -> Rvalue {
    min2(src, dst)
}

#[doc(alias = "blend_lighten")]
fn lighten(src: Deref, dst: Deref) -> Rvalue {
    max2(src, dst)
}

#[doc(alias = "blend_colordodge")]
fn color_dodge(src: Deref, dst: Deref) -> Rvalue {
    let quotient = min2(vec3(1.0), div(dst, sub(vec3(1.0), src)));
    let bright = csel(gequal(src, vec3(1.0)), vec3(1.0), quotient);
    csel(lequal(dst, vec3(0.0)), vec3(0.0), bright)
}

#[doc(alias = "blend_colorburn")]
fn color_burn(src: Deref, dst: Deref) -> Rvalue {
    let quotient = min2(vec3(1.0), div(sub(vec3(1.0), dst), src));
    let dark = csel(lequal(src, vec3(0.0)), vec3(0.0), sub(vec3(1.0), quotient));
    csel(gequal(dst, vec3(1.0)), vec3(1.0), dark)
}

#[doc(alias = "blend_hardlight")]
fn hard_light(src: Deref, dst: Deref) -> Rvalue {
    multiply_or_screen(src, src, dst)
}

#[doc(alias = "blend_softlight")]
fn soft_light(src: Deref, dst: Deref) -> Rvalue {
    let dark = mul(dst, sub(vec3(1.0), dst));
    let polynomial = mul(sub(mul(vec3(16.0), dst), vec3(12.0)), dst);
    let middle = mul(dst, add(polynomial, vec3(3.0)));
    let light = csel(lequal(dst, vec3(0.25)), middle, sub(sqrt(dst), dst));
    let factor = csel(lequal(src, vec3(0.5)), dark, light);
    add(dst, mul(sub(mul(vec3(2.0), src), vec3(1.0)), factor))
}

#[doc(alias = "blend_difference")]
fn difference(src: Deref, dst: Deref) -> Rvalue {
    abs(sub(dst, src))
}

#[doc(alias = "blend_exclusion")]
fn exclusion(src: Deref, dst: Deref) -> Rvalue {
    add(src, sub(dst, mul(vec3(2.0), mul(src, dst))))
}

/// The equations that work on each component alone, in the order of their bits. The four that work
/// on hue, saturation and luminosity follow.
#[doc(alias = "gl_advanced_blend_mode")]
const EQUATIONS: [fn(Deref, Deref) -> Rvalue; 11] = [
    multiply,
    screen,
    overlay,
    darken,
    lighten,
    color_dodge,
    color_burn,
    hard_light,
    soft_light,
    difference,
    exclusion,
];

#[doc(alias = "minv3")]
fn smallest(v: Deref) -> Rvalue {
    min2(min2(swizzle_x(v), swizzle_y(v)), swizzle_z(v))
}

#[doc(alias = "maxv3")]
fn largest(v: Deref) -> Rvalue {
    max2(max2(swizzle_x(v), swizzle_y(v)), swizzle_z(v))
}

#[doc(alias = "lumv3")]
fn luminosity(color: Deref) -> Rvalue {
    let weights = [0.30f32, 0.59, 0.11].map(Constant::from);
    dot(color, Constant::from_values(Type::VEC3, weights.into()))
}

#[doc(alias = "satv3")]
fn saturation(color: Deref) -> Rvalue {
    sub(largest(color), smallest(color))
}

/// Adds an `if`. The functions add the instructions of both branches.
#[doc(alias = "if_tree")]
fn branch(
    to: &mut Emitter<'_>,
    condition: Rvalue,
    then: impl FnOnce(&mut Emitter<'_>),
    otherwise: impl FnOnce(&mut Emitter<'_>),
) {
    let lists = [to.ir.new_list(), to.ir.new_list()];
    to.emit(Inst::If(condition, lists[0], lists[1]));
    let outer = to.to;
    to.to = To::End(lists[0]);
    then(to);
    to.to = To::End(lists[1]);
    otherwise(to);
    to.to = outer;
}

/// Gives `color` the color of `base` with the luminosity of `luminous`.
#[doc(alias = "set_lum")]
fn set_luminosity(to: &mut Emitter<'_>, color: Deref, base: Deref, luminous: Deref) {
    let change = sub(luminosity(luminous), luminosity(base));
    to.set(color, add(base, change));

    let [middle, low, high] = [(); 3].map(|()| to.temp(Type::FLOAT));
    to.set(middle, luminosity(color));
    to.set(low, smallest(color));
    to.set(high, largest(color));

    // Moves the components to the middle until all are from 0 to 1.
    let limit = |to: &mut Emitter<'_>, factor: Rvalue, range: Rvalue| {
        let scaled = div(mul(sub(color, middle), factor), range);
        to.set(color, add(middle, scaled));
    };
    branch(
        to,
        less(low, 0.0f32),
        |to| limit(to, middle.into(), sub(middle, low)),
        |to| {
            let factor = sub(vec3(1.0), middle);
            let is_high = greater(high, 1.0f32);
            branch(
                to,
                is_high,
                |to| limit(to, factor, sub(high, middle)),
                |_| {},
            );
        },
    );
}

/// Gives `color` the hue of `base` with the saturation and the luminosity of others.
#[doc(alias = "set_lum_sat")]
fn set_saturation(
    to: &mut Emitter<'_>,
    color: Deref,
    base: Deref,
    saturated: Deref,
    luminous: Deref,
) {
    let old = to.temp(Type::FLOAT);
    to.set(old, saturation(base));
    let scaled = mul(sub(base, smallest(base)), saturation(saturated));
    branch(
        to,
        greater(old, 0.0f32),
        |to| to.set(color, div(scaled, old)),
        |to| to.set(color, vec3(0.0)),
    );
    set_luminosity(to, color, color, luminous);
}

/// The color without the multiplication with alpha.
fn unmultiplied(to: &mut Emitter<'_>, rgb: Deref, alpha: Deref, premultiplied: Deref) {
    to.set(alpha, swizzle_w(premultiplied));
    let color = swizzle_xyz(premultiplied);
    let is_opaque = equal(color.clone(), Rvalue::swizzle(premultiplied, [3; 4], 3));
    let color = csel(is_opaque, vec3(1.0), div(color, alpha));
    branch(
        to,
        equal(alpha, 0.0f32),
        |to| to.set(rgb, vec3(0.0)),
        |to| to.set(rgb, color),
    );
}

#[doc(alias = "calc_blend_result")]
fn blend(
    to: &mut Emitter<'_>,
    mode: Deref,
    framebuffer: Deref,
    source: Rvalue,
    modes: u32,
) -> Deref {
    let result = to.temp(Type::VEC4);
    let src = to.temp(Type::VEC4);
    to.set(src, source);
    branch(
        to,
        equal(mode, 0u32),
        |to| to.set(result, src),
        |to| {
            let (src_rgb, src_alpha) = (to.temp(Type::VEC3), to.temp(Type::FLOAT));
            let (dst_rgb, dst_alpha) = (to.temp(Type::VEC3), to.temp(Type::FLOAT));
            unmultiplied(to, dst_rgb, dst_alpha, framebuffer);
            unmultiplied(to, src_rgb, src_alpha, src);

            let factor = to.temp(Type::VEC3);
            let outer = to.to;
            for i in (0..32).filter(|i| modes & 1 << i != 0) {
                let (then, otherwise) = (to.ir.new_list(), to.ir.new_list());
                to.emit(Inst::If(equal(mode, 1u32 << i), then, otherwise));
                to.to = To::End(then);
                match i {
                    11 => set_saturation(to, factor, src_rgb, dst_rgb, dst_rgb),
                    12 => set_saturation(to, factor, dst_rgb, src_rgb, dst_rgb),
                    13 => set_luminosity(to, factor, src_rgb, dst_rgb),
                    14 => set_luminosity(to, factor, dst_rgb, src_rgb),
                    _ => {
                        if let Some(equation) = EQUATIONS.get(i) {
                            to.set(factor, equation(src_rgb, dst_rgb));
                        }
                    }
                }
                to.to = To::End(otherwise);
            }
            to.to = outer;

            let [both, only_src, only_dst] = [(); 3].map(|()| to.temp(Type::FLOAT));
            to.set(both, mul(src_alpha, dst_alpha));
            to.set(only_src, mul(src_alpha, sub(1.0f32, dst_alpha)));
            to.set(only_dst, mul(dst_alpha, sub(1.0f32, src_alpha)));
            let color = add(mul(factor, both), mul(src_rgb, only_src));
            to.set_masked(result, add(color, mul(dst_rgb, only_dst)), 0b0111);
            to.set_masked(result, add(add(both, only_src), only_dst), 0b1000);
        },
    );
    result
}
