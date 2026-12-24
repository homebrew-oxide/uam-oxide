#version 460
out vec4 before[2];
layout(vertices = 3) out;
in vec4 not_array;
in vec4 wrong_size[3];
in vec4 unsized[];
out vec4 not_array_output;
out vec4 wrong_output[4];
out vec4 fine[];
patch out vec4 per_patch;
patch in vec4 patch_in;
in Block { vec4 v; } block;
out Block2 { vec4 v; } block2;
layout(vertices = 4) out;
layout(vertices = 100) out;
void main() {
    fine[0] = vec4(1.0);
    fine[gl_InvocationID + 1] = vec4(1.0);
    int i = gl_InvocationID;
    fine[i] = unsized[40];
    gl_out[0].gl_Position = vec4(1.0);
    gl_out[gl_InvocationID].gl_Position = vec4(gl_out.length() + gl_in.length());
    float outer = gl_TessLevelOuter[4];
}
