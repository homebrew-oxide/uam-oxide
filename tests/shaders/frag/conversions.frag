#version 460
layout(location = 0) in vec4 v;
layout(location = 1) flat in ivec4 i;
layout(location = 2) flat in uvec4 u;
layout(location = 0) out vec4 color;
double returns_double(int x) { return x; }
uint returns_unsigned(int x) { return x; }
vec4 choose(vec4 x, uvec4 y) { return x + y; }
vec4 choose(vec4 x, vec4 y) { return x * y; }
vec4 choose(dvec4 x, uvec4 y) { return vec4(x) - y; }
void main() {
    vec4 a = i + v;
    a += u * i;
    uvec4 b = i ^ u;
    b |= i & 3;
    b <<= i;
    dvec4 c = v * 2.0lf + i;
    bool d = i.x < u.x || v.x >= i.y;
    bool e = i == ivec4(1) ^^ u != i;
    float f = d ? 1 : v.y;
    double g = e ? f : i.x;
    a += choose(c, u) + choose(v, u) + choose(c, u);
    switch (u.x) { case 1: a.x = 1; case 2u: a.y = 2; break; default: a.z = 3u; }
    a.x += float(returns_double(2) + returns_unsigned(3) + g);
    color = a + b + vec4(c);
}
