#version 460
layout(points) in;
layout(points, max_vertices = 1) out;
in gl_PerVertex { vec4 gl_Position; } wrong_name[];
out gl_PerVertex { vec4 gl_Position; } named;
out gl_PerVertex { vec4 gl_Position; float unknown; };
uniform gl_PerVertex { vec4 gl_Position; };
void main() { gl_Position = vec4(1.0); EmitVertex(); }
