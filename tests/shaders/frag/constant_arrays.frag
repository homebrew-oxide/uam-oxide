#version 460
#extension GL_ARB_gpu_shader_int64 : require
layout(location = 0) flat in ivec4 i;
layout(location = 0) out vec4 color;
const float a[5] = float[](1.0, 2.0, 1.0, 3.0, 2.5);
const vec2 b[3] = vec2[](vec2(1.0, 2.0), vec2(7.0, 8.0), vec2(2.0, 1.0));
const vec3 c[3] = vec3[](vec3(1.0, 2.0, 2.5), vec3(7.0, 8.0, 9.0), vec3(2.0, 1.0, 7.0));
const bool d[4] = bool[](true, false, false, true);
const ivec3 e[2] = ivec3[](ivec3(1, 2, 3), ivec3(3, 4, 5));
const uint f[3] = uint[](9u, 8u, 7u);
const mat2x3 g[2] = mat2x3[](mat2x3(1.0), mat2x3(3.0, 1.0, 4.0, 1.0, 5.0, 9.0));
const double h[3] = double[](1.0lf, 2.5lf, 3.5lf);
const dvec2 k[2] = dvec2[](dvec2(1.0lf, 2.5lf), dvec2(3.5lf, 0.1lf));
const int64_t l[2] = int64_t[](1L, 0x1234567890abcL);
struct S { float x; vec3 y; int z[2]; };
const S s[2] = S[](S(1.0, vec3(2.0), int[](4, 5)), S(3.0, vec3(5.0, 6.0, 7.0), int[](6, 7)));
void main() {
    color = vec4(a[i.x], b[i.y], a[i.z]) + c[i.w].xyzx + (d[i.x] ? 1.0 : 2.0) + e[i.y].zyxx + f[i.z];
    color.xyz += g[i.x][i.y] + s[i.x].y * s[i.y].z[i.z];
    color.x += float(h[i.x] + k[i.y].y) + float(l[i.x]);
}
