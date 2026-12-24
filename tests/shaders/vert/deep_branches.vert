#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in ivec4 i;
layout(location = 0) out vec4 v[4];
layout(location = 4) flat out dvec4 w;
layout(location = 6) out mat4x3 m;
struct S { vec3 p; vec2 q[2]; };
layout(location = 10) out S t;
void main() {
    gl_Position = a;
    if (a.x > 0.0) { v[i.x] = a;
    if (i.y != 0) { w.yz = dvec2(a.xy);
    if (i.z == 0) { m[2] = a.xyz;
    if (i.x == 3) { t.q[i.y] = a.xy;
    if (bool(i.w)) { v[1].x = a.y;
    if (a.x > 5.0) { m[i.z][1] = 2.0;
    if (i.y != 0) { gl_PointSize = a.x;
    if (i.z == 0) { t = S(a.xyz, vec2[](a.xy, a.zw));
    if (i.x == 8) { w = dvec4(a);
    if (bool(i.w)) { gl_Position.y = -a.y;
    if (a.x > 10.0) { v[i.x] = a;
    if (i.y != 0) { w.yz = dvec2(a.xy);
    if (i.z == 0) { m[2] = a.xyz;
    if (i.x == 13) { t.q[i.y] = a.xy;
    if (bool(i.w)) { v[1].x = a.y;
    if (a.x > 15.0) { m[i.z][1] = 2.0;
    if (i.y != 0) { gl_PointSize = a.x;
    if (i.z == 0) { t = S(a.xyz, vec2[](a.xy, a.zw));
    if (i.x == 18) { w = dvec4(a);
    if (bool(i.w)) { gl_Position.y = -a.y;
    if (a.x > 20.0) { v[i.x] = a;
    if (i.y != 0) { w.yz = dvec2(a.xy);
    if (i.z == 0) { m[2] = a.xyz;
    if (i.x == 23) { t.q[i.y] = a.xy;
    }}}}}}}}}}}}}}}}}}}}}}}}
}
