#version 460
in vec4 value[];
layout(max_vertices = 1, points) out;
void main() { int i = value.length() + gl_in.length(); gl_Position = vec4(i); EmitVertex(); }
