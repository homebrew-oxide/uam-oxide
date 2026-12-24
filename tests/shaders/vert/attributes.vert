#version 460
layout(location = 0) in vec4 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in float weight;
layout(location = 4) in ivec4 bones;
layout(location = 5) in uvec2 flags;
layout(location = 6) in int single;
layout(location = 7) in uint unsigned_single;
layout(location = 8) in mat3 tangent_frame;
layout(location = 0) out vec3 out_normal;
layout(location = 1) out vec2 out_uv;
layout(location = 2) flat out ivec4 out_bones;
layout(location = 3) flat out uvec3 out_flags;
layout(location = 4) out mat3 out_frame;
layout(std140, binding = 0) uniform Transform { mat4 model; mat4 view; mat4 projection; } transform;
void main() {
    gl_Position = transform.projection * transform.view * transform.model * position;
    out_normal = mat3(transform.model) * normal * weight;
    out_uv = uv.yx;
    out_bones = bones * single;
    out_flags = uvec3(flags, unsigned_single) << 2u;
    out_frame = tangent_frame * mat3(transform.view);
}
