#version 460
layout(points, max_vertices = 1) out;
void main() { gl_Position = vec4(1.0); EmitVertex(); }
