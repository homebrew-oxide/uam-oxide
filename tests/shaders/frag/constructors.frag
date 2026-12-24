#version 460
layout(location = 0) in vec4 v;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color;
void main() {
    mat4 a = mat4(2.0);
    mat3 b = mat3(a);
    mat4x2 c = mat4x2(b);
    mat2x4 d = mat2x4(v.x);
    mat3x2 e = mat3x2(v, i.xy);
    mat2 f = mat2(1.0, v.yz, 3.0);
    mat3 g = mat3(1.0, 2.0, 3.0, v.xyz, i.xyz);
    dmat2 h = dmat2(f);
    vec4 j = vec4(f);
    vec3 k = vec3(1.0, v);
    vec4 l = vec4(v.x, 2, i.z, true);
    ivec3 m = ivec3(v.xy, 1u);
    bvec4 n = bvec4(v.x, 0, i.y, 2.5);
    uvec2 o = uvec2(true, v.x);
    dvec3 p = dvec3(v.xy, 1.0lf);
    float q = float(v) + float(a) + float(m);
    vec2 r = vec2(c), s = vec2(3.0, 4.0);
    color = j + l + vec4(k, q) + vec4(m, o.x) + vec4(n) + vec4(p, 1.0) + d[1] + vec4(e[2], r + s);
    color.xy += c[2] + vec2(h[1]);
    color.xyz += g[2] + b[1];
}
