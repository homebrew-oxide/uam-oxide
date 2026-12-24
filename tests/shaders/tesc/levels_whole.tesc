#version 460
layout(vertices = 4) out;
layout(location = 0) in vec4 a[];
layout(location = 0) out vec4 b[];
void main() {
    float outer[4] = float[4](a[0].x, a[1].x, a[2].x, a[3].x);
    gl_TessLevelOuter = outer;
    gl_TessLevelInner = float[2](outer[1], outer[2]);
    float back[4] = gl_TessLevelOuter;
    b[gl_InvocationID] = a[gl_InvocationID] * back[gl_InvocationID];
}
