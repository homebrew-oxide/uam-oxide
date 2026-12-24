#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 v;
layout(binding = 0) uniform Input { int i; };
layout(shared, binding = 1) uniform A { vec4 a; mat3 m; float unused; } a[2][3];
struct Part { float x; vec3 y; };
layout(packed, binding = 7) uniform B { vec4 a[3]; float unused; Part s[2]; } b[2];
layout(std430, row_major, binding = 0) buffer C { mat3x2 m; vec3 list[]; } c[2][2];
layout(std140, binding = 9) uniform D { layout(offset = 32) vec4 first; layout(align = 64) vec3 second; layout(column_major) mat2x3 third; };
void main() {
    color = a[1][i].a + vec4(a[i][2].m * v.xyz, 1.0) + a[0][0].a + b[1].a[i] + vec4(b[0].s[i].y, b[0].s[1].x);
    c[1][i].list[i] = v.xyz; c[0][1].m[i] = v.xy; color += first + vec4(third * second.xy, 0.0) + vec4(c[i][0].list.length(), c[1][1].m * v.xyz, 0.0);
}
