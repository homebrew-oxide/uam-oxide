#version 320 es
layout(vertices = 2) out;
in highp vec4 a[];
out highp vec4 b[];
patch out highp vec4 c;
void main() {
    b[gl_InvocationID] = a[gl_InvocationID];
    c = vec4(1.0);
    gl_TessLevelOuter[1] = 2.0;
    gl_out[gl_InvocationID].gl_Position = a[0];
}
