#version 460
#extension GL_ARB_bindless_texture : require
layout(location = 0) in vec4 position;
layout(location = 1) in uvec2 handle;
layout(location = 0) flat out sampler2D tex;
layout(location = 1) out vec4 v;
void main() {
    gl_Position = position;
    tex = sampler2D(handle);
    v = textureLod(sampler2D(handle), position.xy, 0.0);
}
