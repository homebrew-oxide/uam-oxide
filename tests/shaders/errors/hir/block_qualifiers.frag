//: 0:0(0): error: invalid qualifier for block 'A':
//: 0:0(0): error: invalid qualifier for block 'B': bindless_image
#version 460
#extension GL_ARB_bindless_texture : enable
layout(location = 0) out vec4 color;
layout(bound_sampler, binding = 0) buffer A { vec4 a; };
layout(bindless_image, bound_image, binding = 1) buffer B { vec4 b; };
void main() { color = vec4(1.0); }
