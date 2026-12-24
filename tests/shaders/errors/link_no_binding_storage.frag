#version 460
layout(location = 0) out vec4 color;
buffer Block { vec4 v; } block;
void main() { color = block.v; }
