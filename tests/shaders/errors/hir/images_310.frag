//: 0:14(1): error: all image uniforms must have a format layout qualifier
//: 0:14(1): error: image variables of format other than r32f, r32i or r32ui must be qualified `readonly' or `writeonly'
//: 0:15(1): error: all image uniforms must have a format layout qualifier
//: 0:17(1): error: illegal type for a varying variable
//: 0:17(1): error: fragment shader input cannot have type bool
//: 0:18(1): error: fragment shader output cannot have an array of arrays
//: 0:19(47): error: arrays of arrays interface blocks are not allowed
//: 0:0(0): error: unsized array `first' definition: only last member of a shader storage block can be defined as unsized array
//: 0:21(1): error: array size must be explicitly or implicitly defined
//: 0:21(1): warning: empty declaration
#version 310 es
precision highp float;
precision highp image2D;
layout(binding = 0) uniform image2D plain;
layout(binding = 0) uniform writeonly image2D written;
layout(location = 0) out vec4 color;
in bool flag;
in vec2 list[2][2];
layout(binding = 0) uniform Block { vec4 v; } blocks[2][2];
layout(binding = 0) buffer Storage { float first[]; float last[]; };
float[];
void main() { color = vec4(1.0); }
