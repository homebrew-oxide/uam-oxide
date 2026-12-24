#version 460
#extension GL_ARB_bindless_texture : enable
layout(location = 0) out vec4 color;
layout(bindless_sampler) uniform float bindless_float;
layout(bindless_image) uniform sampler2D wrong_kind;
layout(bindless_sampler) uniform image2D wrong_kind2;
layout(bound_image) uniform sampler2D wrong_kind3;
in sampler2D smooth_handle;
layout(bindless_sampler) uniform;
layout(bound_sampler) uniform;
struct Handles { sampler2D s; };
layout(bindless_sampler) uniform Handles handles;
layout(rgba8) uniform image2D fine;
void main() {
    sampler2D s = sampler2D(uvec2(1u));
    s = sampler2D(uvec2(1u), 2u);
    s = s + s;
    bool same = s == s;
    layout(bindless_sampler) sampler2D local;
    const sampler2D constant = sampler2D(uvec2(1u));
    color = texture(s, vec2(0.0));
}
