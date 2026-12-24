#version 460
layout(xfb_buffer = 0, xfb_stride = 12) out;
layout(xfb_buffer = 0, xfb_offset = 0) out double a;
void main() { gl_Position = vec4(1.0); a = 1.0; }
