#version 460
layout(points) in;
layout(points, max_vertices = 1) out;
void main() { gl_Position = gl_in[0].gl_Position; EmitVertex(); }
out gl_PerVertex { vec4 gl_Position; };
in gl_PerVertex { vec4 gl_Position; } gl_in[];
