#version 330
layout(location = 1 + 1) out vec4 b;
layout(std140) uniform Block { layout(align = 32) vec4 d; } block;
void main() {}
