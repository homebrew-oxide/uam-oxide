#version 460
layout(xfb_buffer = 2, xfb_stride = 64) out;
layout(xfb_buffer = 2, xfb_offset = 0) out Data {
    vec4 a;
    layout(xfb_offset = 32) vec2 b;
    vec2 c;
} data;
layout(xfb_buffer = 3, xfb_offset = 0) out Loose { vec4 x; vec2 y; vec2 z[3]; };
struct S { vec4 x; float y[2]; };
layout(xfb_buffer = 1, xfb_offset = 8) out S s[2];
layout(xfb_buffer = 0, xfb_offset = 0) out mat3 m;
void main() {
    gl_Position = vec4(0.0);
    data.a = vec4(1.0);
    data.b = vec2(1.0);
    data.c = vec2(2.0);
    x = vec4(3.0);
    y = vec2(4.0);
    z[1] = vec2(5.0);
    s[0].x = vec4(1.0);
    s[1].y[1] = 2.0;
    m = mat3(1.0);
}
