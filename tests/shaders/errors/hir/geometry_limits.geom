//: 0:5(24): error: maximum output vertices (2000) exceeds GL_MAX_GEOMETRY_OUTPUT_VERTICES
//: 0:4(19): error: invocations (100) exceeds GL_MAX_GEOMETRY_SHADER_INVOCATIONS
#version 460
layout(triangles, invocations = 100) in;
layout(triangle_strip, max_vertices = 2000) out;
void main() { }
