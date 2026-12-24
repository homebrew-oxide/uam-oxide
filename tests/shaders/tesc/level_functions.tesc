#version 460
layout(vertices = 4) out;
void set(out float outer[4], inout float inner[2]) { outer[0] = 1.0; outer[3] = 2.0; inner[1] += 1.0; }
void main() {
    float copy[4] = gl_TessLevelOuter;
    gl_TessLevelInner = float[2](1.0, 2.0);
    gl_TessLevelOuter[gl_InvocationID] = copy[2];
    set(gl_TessLevelOuter, gl_TessLevelInner);
    gl_TessLevelInner[gl_InvocationID & 1] += gl_TessLevelOuter[1];
}
