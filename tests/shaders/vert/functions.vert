#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 0) out vec4 o;
const float table[8] = float[](0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5);
void swap(inout vec4 x, inout vec4 y) { vec4 t = x; x = y; y = t; }
void split(in vec4 v, out vec2 lo, out vec2 hi) { lo = v.xy; hi = v.zw; }
float pick(int i) { return table[i & 7]; }
float early(float x) { if (x < 0.0) return -1.0; if (x > 10.0) { return 10.0; } return x * x; }
vec3 overload(vec3 v) { return v.zyx; }
vec3 overload(vec2 v) { return v.xyx; }
void main() {
    vec4 x = a, y = b;
    swap(x, y);
    vec2 lo, hi;
    split(x, lo, hi);
    o = vec4(overload(lo) + overload(y.xyz), early(hi.x) + pick(int(b.w)));
    gl_Position = x + y.wzyx;
}
