#version 460
struct Bone { mat4x3 matrix; vec4 color; };
layout(std430, binding = 1) readonly buffer Bones { uint count; Bone bones[]; };
layout(std140, binding = 0) uniform Camera { layout(row_major) mat4 view_projection; vec3 eye; float time; };
layout(location = 0) in vec3 position;
layout(location = 1) in uvec4 index;
layout(location = 2) in vec4 weight;
layout(location = 0) out Vertex { vec4 color; vec3 view; flat uint id; } v;
void main() {
    vec3 p = vec3(0.0);
    vec4 c = vec4(0.0);
    for (int i = 0; i < 4; ++i) {
        uint b = min(index[i], count - 1u);
        p += bones[b].matrix * vec4(position, 1.0) * weight[i];
        c += bones[b].color * weight[i];
    }
    v.color = c;
    v.view = normalize(eye - p);
    v.id = uint(bones.length());
    gl_Position = view_projection * vec4(p, 1.0);
}
