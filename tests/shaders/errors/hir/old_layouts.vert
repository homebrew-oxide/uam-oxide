//: 0:5(1): error: `layout' qualifier may not be used with `attribute' or `varying'
//: 0:6(1): error: shader output explicit location requires GL_ARB_separate_shader_objects extension or GLSL 4.20
//: 0:6(1): error: `layout' qualifier may not be used with `attribute' or `varying'
#version 330
layout(location = 0) attribute vec4 a;
layout(location = 1) varying vec4 b;
void main() { gl_Position = a; }
