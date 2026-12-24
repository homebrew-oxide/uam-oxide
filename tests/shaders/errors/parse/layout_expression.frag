//: 0:4(8): error: compile-time constant expressions require GLSL 4.40 or ARB_enhanced_layouts
//: 0:5(9): error: syntax error, unexpected ';'
#version 330
layout(location = 1 + 1) in vec4 a;
int b = ;
