#version 460
#extension GL_ARB_bindless_texture : enable
layout(bound_sampler) uniform;
layout(bound_image) uniform;
layout(binding = 0) uniform sampler2D image;
layout(location = 0) in vec2 at;
layout(location = 0) out vec4 color;
void main() {
    color = texture(image, at);
}
