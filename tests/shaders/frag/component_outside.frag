#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color[3];
struct S { vec3 v; dvec2 d; };
int five = 5;
void main() {
    vec4 b = a;
    b[five] = 2.0;
    vec4 c[2];
    c[0] = a;
    c[1] = a.wzyx;
    c[1][five - 1] = a.x;
    mat3 m = mat3(a.x);
    m[1][-five] = a.y;
    S s = S(a.xyz, dvec2(a.zw));
    s.v[five * 6] = a.z;
    s.d[five] = 1.0LF;
    color[0] = b;
    color[1] = c[0] * c[1] + vec4(m[1], s.v.y);
    color[2] = vec4(s.d, a.xy);
    color[2][five] = a.w;
}
