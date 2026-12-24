#version 460
layout(location = 0) in ivec4 a;
layout(location = 0) out vec4 r;
float pick(float x) { return x; }
float pick(double x) { return float(x) * 2.0; }
float two(uint x, float y) { return y + float(x); }
float two(double x, double y) { return float(y * x); }
float three(float x) { return x; }
float three(double x) { return float(x) + 1.0; }
float vectors(vec2 x, ivec2 y) { return x.x + float(y.y); }
float vectors(dvec2 x, ivec2 y) { return float(x.x) - float(y.y); }
void main() {
    r = vec4(pick(a.x), two(uint(a.x), a.y), two(uint(a.x), float(a.y)), vectors(a.xy, a.zw));
    r.x += two(1.5, a.z) + three(a.x) + three(uint(a.y)) + pick(uint(a.w)) + vectors(uvec2(a.xy), a.xy);
    gl_Position = r;
}
