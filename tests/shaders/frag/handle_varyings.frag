#version 460
#extension GL_ARB_bindless_texture : require
layout(location = 0) flat in sampler2D tex;
layout(location = 1) flat in uvec2 handle;
layout(location = 2) in vec2 uv;
layout(location = 0) out vec4 color;
vec4 look(sampler2D s, vec2 at) { return texture(s, at) + textureLodOffset(s, at, 1.0, ivec2(1, -2)); }
void main() {
    sampler2D chosen = uv.x > 0.5 ? tex : sampler2D(handle);
    color = look(tex, uv) + look(sampler2D(handle), uv.yx);
    color += texture(chosen, uv);
}
