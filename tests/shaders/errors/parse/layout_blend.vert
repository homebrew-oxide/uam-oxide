//: 0:5(8): error: advanced blending layout qualifiers require ESSL 3.20 or KHR_blend_equation_advanced
//: 0:5(8): error: advanced blending layout qualifiers only valid in fragment shaders
//: 0:5(1): error: invalid output layout qualifiers used
#version 460
layout(blend_support_all_equations) out;
