#version 460
layout(vertices = 3) out;
layout(location = 0) in vec3 normal[];
layout(location = 1) in vec2 uv[];
layout(location = 0) out vec3 out_normal[];
layout(location = 1) out vec2 out_uv[];
layout(location = 2) patch out vec4 patch_color;
layout(location = 3) patch out float patch_extra[2];
layout(std140, binding = 0) uniform Level { float inner; float outer; vec3 eye; };
void main() {
    out_normal[gl_InvocationID] = normal[gl_InvocationID];
    out_uv[gl_InvocationID] = uv[gl_InvocationID] * 2.0;
    gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
    if (gl_InvocationID == 0) {
        gl_TessLevelInner[0] = inner;
        gl_TessLevelOuter[0] = outer;
        gl_TessLevelOuter[1] = outer * 0.5;
        gl_TessLevelOuter[2] = distance(eye, gl_in[2].gl_Position.xyz);
        patch_color = vec4(gl_PatchVerticesIn, gl_PrimitiveID, 0, 1);
        patch_extra[0] = 1.0; patch_extra[1] = inner;
    }
}
