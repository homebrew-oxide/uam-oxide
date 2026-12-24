//: 0:10(12): error: sampler and image types can only be converted to a pair of 32-bit unsigned integers
//: 0:11(11): error: sampler and image types can only be converted to a pair of 32-bit unsigned integers
//: 0:13(11): error: sampler and image types can only be converted to a pair of 32-bit unsigned integers
#version 460
#extension GL_ARB_bindless_texture : enable
layout(bindless_sampler) uniform sampler2D s;
layout(bindless_image, r32f) uniform image2D i;
layout(location = 0) out vec4 color;
void main() {
    ivec2 a = ivec2(s);
    vec4 b = vec4(i);
    uvec2 c = uvec2(s);
    uint d = uint(s);
    color = vec4(c, a);
}
