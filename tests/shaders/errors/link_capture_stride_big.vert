#version 460
layout(xfb_buffer = 0, xfb_stride = 4000) out;
layout(xfb_buffer = 0, xfb_offset = 0) out float a;
void main() { gl_Position = vec4(1.0); a = 1.0; }
