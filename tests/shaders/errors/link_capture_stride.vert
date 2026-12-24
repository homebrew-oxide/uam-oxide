#version 460
layout(xfb_buffer = 0, xfb_stride = 4) out;
layout(xfb_buffer = 0, xfb_offset = 0) out vec4 a;
void main() { gl_Position = a = vec4(1.0); }
