#version 460
in vec4 unlocated;
in vec2 also_unlocated;
layout(location = 0) in vec4 array[2];
layout(location = 4) in mat2x4 m24;
struct Material { vec4 diffuse; vec3 specular; float power; };
layout(location = 0) out Material material;
layout(location = 5) out vec4 rest;
void main() {
    material.diffuse = array[gl_VertexID & 1];
    material = Material(array[0], array[1].xyz, m24[0].w);
    rest = m24 * also_unlocated + unlocated;
    gl_Position = transpose(m24) * unlocated * mat4x2(1.0);
}
