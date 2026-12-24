#version 460
layout(vertices = 3) out;
layout(location = 0) in vec4 value[];
layout(location = 1) flat in int number[];
layout(location = 0) out vec4 result[];
layout(location = 1) out vec4 lists[][3];
layout(location = 4) patch out vec4 shared_value;
layout(location = 5) patch out mat3 shared_matrix;
void main() {
    int n = number[gl_InvocationID];
    result[gl_InvocationID] = value[gl_InvocationID];
    // Only this component may be written, other invocations write the rest.
    result[gl_InvocationID][n] = 1.0;
    result[gl_InvocationID].zyx[n] += 2.0;
    result[gl_InvocationID].wz[1] = 3.0;
    lists[gl_InvocationID][n & 1] = value[0];
    lists[gl_InvocationID][2][n] = value[1].x;
    shared_value[gl_InvocationID] = value[gl_InvocationID].x;
    shared_value[3] = 4.0;
    shared_matrix[gl_InvocationID] = value[gl_InvocationID].xyz;
    shared_matrix[1][n] = 5.0;
    barrier();
    gl_TessLevelOuter[gl_InvocationID] = result[(gl_InvocationID + 1) % 3][n] + shared_value[n];
    gl_TessLevelInner[0] = shared_matrix[n][n];
}
