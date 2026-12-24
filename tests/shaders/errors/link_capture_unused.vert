#version 460
layout(xfb_buffer = 0, xfb_offset = 0) out vec4 a;
layout(xfb_buffer = 0, xfb_offset = 16) out vec4 b[2][3];
void main() { gl_Position = vec4(0.0); a = vec4(1.0); }
