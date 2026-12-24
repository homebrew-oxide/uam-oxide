#version 460
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
struct Inner { float a; ivec2 b; };
struct Outer { Inner inner; mat2x3 m; Inner list[2]; };
const Outer fixed_value = { { 1.0, { 2, 3 } }, { { 1.0, 2.0, 3.0 }, { 4.0, 5.0, 6.0 } }, { { 7.0, { 8, 9 } }, { 10, { 11, 12 } } } };
void main() {
    Outer o = { { v.x, { 1, 2 } }, { v.xyz, { v.x, 1, 2u } }, { { 1.0, ivec2(3) }, { v.w, { int(v.y), 4 } } } };
    float sized[] = { 1.0, v.y, 3, 4u };
    vec2 nested[2][2] = { { { 1.0, 2.0 }, v.xy }, { vec2(3.0), { v.z, 4.0 } } };
    color = vec4(o.m[1], o.list[1].a) + vec4(sized[2], nested[1][0], float(sized.length()));
    color += fixed_value.inner.a * float(fixed_value.list[1].b.y) * fixed_value.m[1].xyzz;
}
