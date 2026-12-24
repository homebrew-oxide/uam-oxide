#version 460
#extension GL_ARB_shader_stencil_export : require
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color[2];
layout(std430, binding = 0) buffer Out { vec4 r; };
void main() {
    vec4 sum = a; int s = i.x; dvec2 d = dvec2(a.xy); vec4 arr[3] = vec4[](a, a.yxwz, a.zzzz); mat3 m = mat3(a.x);
    struct S { vec3 p; ivec2 q; } t = S(a.xyz, i.xy);
    if (a.x > 0.0) { gl_FragDepth = sum.y;
    if (i.y != 1) { gl_FragStencilRefARB = s;
    if (i.z == 0 || a.y < 2.0) { color[0].yz = sum.xy;
    if (!(a.z > 3.5)) { color[1] = a;
    if (bool(i.w)) { sum.x += 1.0; d.y = 3.0lf;
    if (i.x + 5 == 0) { arr[1] = sum;
    if (0 != s) { m[i.x] = a.xyz;
    if (uint(i.y) == 0u) { t.q.y = 3; s ^= 3;
    if (a.x > 8.0) { t = S(a.yzx, i.zw);
    if (i.y != 9) { color[1].w = a.x;
    if (i.z == 0 || a.y < 10.0) { gl_FragDepth = sum.x;
    if (!(a.z > 11.5)) { gl_SampleMask[0] = s;
    if (bool(i.w)) { gl_FragDepth = sum.y;
    if (i.x + 13 == 0) { gl_FragStencilRefARB = s;
    if (0 != s) { color[0].yz = sum.xy;
    if (uint(i.y) == 0u) { color[1] = a;
    if (a.x > 16.0) { sum.x += 1.0; d.y = 3.0lf;
    if (i.y != 17) { arr[1] = sum;
    if (i.z == 0 || a.y < 18.0) { m[i.x] = a.xyz;
    if (!(a.z > 19.5)) { t.q.y = 3; s ^= 3;
    if (bool(i.w)) { t = S(a.yzx, i.zw);
    if (i.x + 21 == 0) { color[1].w = a.x;
    if (0 != s) { gl_FragDepth = sum.x;
    if (uint(i.y) == 0u) { gl_SampleMask[0] = s;
    if (a.x > 24.0) { gl_FragDepth = sum.y;
    if (i.y != 25) { gl_FragStencilRefARB = s;
    }}}}}}}}}}}}}}}}}}}}}}}}}}
    color[0] += arr[i.x] + vec4(d, t.p.x, t.q.y) + m[1].xyzz + sum;
}
