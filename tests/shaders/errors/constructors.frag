#version 460
layout(location = 0) out vec4 color;
struct Pair { float a; int b; };
struct Nested { Pair p; vec2 v; };
layout(binding = 0) uniform sampler2D tex;
subroutine float kind(float x);
subroutine uniform kind chosen;
void nothing() {}
void main() {
    vec4 v;
    v = vec4(1.0, 2.0);
    v = vec4(1.0, 2.0, 3.0, 4.0, 5.0);
    v = vec4(vec4(1.0), 1.0);
    v = vec4(tex);
    v = vec4(nothing());
    v = vec4();
    mat4 m = mat4(mat3(1.0), 1.0);
    m = mat4(1.0, 2.0);
    m = mat4(tex);
    Pair p = Pair(1.0);
    p = Pair(1.0, 2, 3);
    p = Pair(1.0, 2.0);
    p = Pair(true, 2);
    float a[2] = float[2](1.0);
    a = float[2](1.0, 2.0, 3.0);
    a = float[2](1.0, true);
    a = float[](1.0, Pair(1.0, 2));
    Pair q[2] = Pair[](Pair(1.0, 2), 3.0);
    float z[1] = float[]();
    sampler2D s = sampler2D(1);
    v = Unknown(1.0);
    vec4 w = {1.0, 2.0};
    vec4 x = {1.0, 2.0, true, tex};
    mat2 y = {vec2(1.0), vec3(1.0)};
    mat2 y2 = {vec2(1.0)};
    float f = {1.0};
    Pair i = {1.0};
    Pair i2 = {1.0, 2.0};
    Nested n = {{1.0, 2}, 3.0};
    float o[2] = {1.0, 2.0, 3.0};
    float o2[2] = {1.0, tex};
    color = vec4(1.0)(2.0);
}
