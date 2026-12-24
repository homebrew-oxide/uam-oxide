//: 0:4(1): error: this tessellation control shader output layout specifies 3 vertices, but a previous output is declared with size 4
#version 460
out float a[4];
layout(vertices = 3) out;
void main() { a[gl_InvocationID] = 1.0; }
