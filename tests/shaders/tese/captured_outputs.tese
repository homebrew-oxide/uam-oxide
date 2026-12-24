#version 460
layout(triangles, fractional_odd_spacing, cw) in;
layout(xfb_buffer = 0, xfb_offset = 0) out vec4 a;
layout(xfb_buffer = 0, xfb_offset = 16) out dvec4 b;
void main() {
    gl_Position = gl_in[1].gl_Position;
    a = gl_in[2].gl_Position;
    b = dvec4(a);
}
