#version 460
layout(vertices = 4) out;
layout(location = 0) in Vertex { vec4 color; flat int id; } vin[];
layout(location = 0) out Vertex { vec4 color; flat int id; } vout[];
layout(location = 4) patch out Shared { float total; vec4 corners[4]; } common_data;
void main() {
    vout[gl_InvocationID].color = vin[gl_InvocationID].color;
    vout[gl_InvocationID].id = vin[gl_InvocationID].id + gl_InvocationID;
    common_data.corners[gl_InvocationID] = vin[gl_InvocationID].color * 0.25;
    barrier();
    vec4 sum = vec4(0.0);
    for (int i = 0; i < gl_PatchVerticesIn; i++) sum += vout[i].color;
    if (gl_InvocationID == 0) common_data.total = sum.x;
    gl_TessLevelOuter = float[4](1.0, 2.0, 3.0, sum.y);
    gl_TessLevelInner = float[2](sum.z, 4.0);
    gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
    gl_out[gl_InvocationID].gl_PointSize = gl_in[gl_InvocationID].gl_PointSize;
    gl_out[gl_InvocationID].gl_ClipDistance[0] = gl_in[gl_InvocationID].gl_ClipDistance[1];
}
