#version 460
layout(binding = 0) uniform sampler2D heights;
layout(binding = 1) uniform samplerBuffer points;
layout(binding = 2, r32ui) uniform uimage2D counter;
layout(location = 0) in vec2 p;
void main() {
    float h = textureLod(heights, p, 0.0).r + texture(heights, p + 0.5).g;
    vec4 q = texelFetch(points, gl_VertexID);
    imageAtomicAdd(counter, ivec2(gl_VertexID, 0), 1u);
    gl_Position = vec4(p, h, 1.0) + q;
}
