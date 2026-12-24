//: 0:4(1): error: vertices (33) exceeds GL_MAX_PATCH_VERTICES
#version 460
layout(vertices = 33) out;
out float a[];
void main() { a[gl_InvocationID] = 1.0; }
