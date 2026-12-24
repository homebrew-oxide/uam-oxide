//: 0:4(8): error: advanced blending layout qualifiers require ESSL 3.20 or KHR_blend_equation_advanced
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
layout(blend_support_multiply) out;
int a = ;
