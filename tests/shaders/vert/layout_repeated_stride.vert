#version 460
layout(xfb_buffer = 0, xfb_stride = 16) out;
layout(xfb_buffer = 0, xfb_stride = 16) out;
layout(xfb_offset = 0) out vec4 a;
layout(location = 0) in vec4 b;
void main() {
    a = b;
    gl_Position = b;
}
