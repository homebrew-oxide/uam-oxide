#version 460
layout(location = 0) out vec4 color;
uniform vec4 v;
uniform float array[4];
uniform struct Pair { float a; vec2 b; } pair;
void main() { color = v + array[2] + pair.b.y; }
