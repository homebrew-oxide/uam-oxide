#version 460
layout(vertices = 3) out;
layout(std430, binding = 0) buffer B { mat3x4 m[60]; };
#define EACH(X) X(0, 1, 2) X(1, 2, 3) X(2, 3, 4) X(3, 4, 5) X(4, 5, 6) X(5, 6, 7) X(6, 7, 8) X(7, 8, 9) X(8, 9, 10) X(9, 10, 11) X(10, 11, 12) X(11, 12, 13) X(12, 13, 14) X(13, 14, 15) X(14, 15, 16) X(15, 16, 17) X(16, 17, 18) X(17, 18, 19) X(18, 19, 0) X(19, 0, 1)
#define LOAD(i, j, k) mat3x4 m##i = m[i]; vec4 a##i = gl_in[i % 3].gl_Position * m[j][0];
#define MIX(i, j, k) m##i = m##j + m##i; a##i = a##j.wzyx + m##k[1];
#define ADD(i, j, k) sum += m##i[0] * m##i[1] + m##i[2] * a##i;
void main() {
    vec4 sum = vec4(1);
    EACH(LOAD)
    EACH(MIX)
    EACH(ADD)
    gl_out[gl_InvocationID].gl_Position = sum; barrier(); gl_TessLevelOuter[0] = gl_out[0].gl_Position.x;
}
