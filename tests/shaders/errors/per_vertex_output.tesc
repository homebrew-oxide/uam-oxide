#version 460
layout(vertices = 3) out;
out gl_PerVertex { vec4 gl_Position; } wrong[];
out gl_PerVertex { vec4 gl_Position; };
in gl_PerVertex { vec4 gl_Position; } wrong2[];
void main() { gl_out[gl_InvocationID].gl_Position = vec4(1.0); }
