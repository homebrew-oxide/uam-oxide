//: 0:5(1): error: shader input explicit location requires GL_ARB_separate_shader_objects extension or GLSL 4.20
//: 0:5(1): warning: `layout' qualifier may not be used with `attribute' or `varying'
#version 330
#extension GL_ARB_fragment_coord_conventions : enable
layout(location = 0) varying vec4 a;
out vec4 color;
void main() { color = a; }
