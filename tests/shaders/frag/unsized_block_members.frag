#version 460
layout(location = 0) out vec4 color;
layout(std430, binding = 0) buffer Block { float first[]; float last; } block;
layout(std140, binding = 0) uniform Block2 { float first[]; } block2;
void main() { color = vec4(block.first[2] + block.last + block2.first[1]); }
