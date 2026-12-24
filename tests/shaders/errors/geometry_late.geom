#version 460
in vec4 value[];
layout(max_vertices = 1, points) out;
void main() { gl_Position = value[4] + gl_in[5].gl_Position; EmitVertex(); }
layout(points) in;
