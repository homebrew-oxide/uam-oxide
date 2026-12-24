#version 460
layout(location = 0) out vec4 color;
layout(std140, binding = 0) uniform A { vec4 v[5000]; } a;
void main() { color = a.v[4999]; }
