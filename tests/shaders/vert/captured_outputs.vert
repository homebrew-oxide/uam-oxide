#version 460
layout(xfb_buffer = 0, xfb_stride = 32) out;
layout(xfb_buffer = 0, xfb_offset = 0) out vec4 a;
layout(xfb_buffer = 0, xfb_offset = 16) out vec4 b;
layout(xfb_buffer = 1, xfb_offset = 0) out gl_PerVertex { vec4 gl_Position; };
void main() { gl_Position = a = b = vec4(1.0); }
