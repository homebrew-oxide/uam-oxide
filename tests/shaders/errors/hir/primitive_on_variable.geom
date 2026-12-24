//: 0:4(1): error: Primitive type may only be specified on GS input or output layout declaration, not on variables.
//: 0:7(1): error: Primitive type may only be specified on GS input or output layout declaration, not on variables.
#version 460
layout(triangle_strip) out vec4 b;
layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(points) uniform float c;
void main() { }
