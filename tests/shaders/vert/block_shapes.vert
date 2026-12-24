#version 460
struct Inner { vec3 a; float b; };
struct Outer { Inner list[2]; mat2x3 m; bool flags[3]; };
layout(std140, binding = 0) uniform Std140 {
    float f;
    layout(offset = 32) vec3 v;
    layout(align = 64) float g;
    Outer o;
} a;
layout(std430, binding = 0) readonly buffer Std430 {
    float f;
    vec3 v;
    Outer o[2];
    layout(row_major) mat4x3 r;
    vec2 rest[];
} b;
layout(shared, binding = 1) uniform Shared { float f[3]; Outer o; } c[2];
layout(packed, binding = 3) uniform Packed { float f[3]; dvec3 d; } d[5];
layout(row_major, std140, binding = 8) uniform RowMajor {
    mat3x2 m;
    layout(column_major) mat3x2 n;
    dmat4 big;
};
void main() {
    gl_Position = vec4(a.v, a.g) + vec4(b.o[1].list[0].a, b.rest[gl_VertexID].y) + c[1].f[2];
    gl_Position += d[3].f[0] + vec4(m * vec3(1.0), n[1]) + vec4(big[2]);
    gl_Position += float(b.o[0].flags[1]) + b.r[1].x;
}
