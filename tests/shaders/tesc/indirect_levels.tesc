#version 460
layout(vertices = 1) out;
layout(location = 0) in vec4 value[gl_MaxPatchVertices];
layout(location = 0) out vec4 result[1];
void main() {
    int side = gl_PrimitiveID & 3;
    gl_TessLevelOuter[side] = 3.0;
    gl_TessLevelInner[side & 1] = value[side].x;
    result[gl_InvocationID] = value[side + 1] + vec4(gl_in[side].gl_Position.zw, 0.0, gl_TessLevelOuter[side]);
    memoryBarrierBuffer();
}
