#version 460
#extension GL_ARB_bindless_texture : enable
layout(bindless_sampler) uniform;
layout(bound_sampler) uniform;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D s;
void main() { color = texture(s, vec2(0.0)); }
