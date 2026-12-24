#version 460
layout(vertices = 3) out;
layout(location = 1) in vec4 a[][2];
layout(location = 1) out vec4 b[][3];
layout(location = 9) patch out vec4 c[2];
int five = 5;
void main() {
    b[gl_InvocationID][five] = a[1][five];
    c[five] = a[0][0];
    barrier();
    b[gl_InvocationID][1] = b[1][five + 1] + c[five - 1];
    gl_TessLevelOuter[five] = 2.0;
    gl_TessLevelInner[five] = a[0][1].x;
}
