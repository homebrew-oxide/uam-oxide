#version 460
layout(location = 0) out vec4 color;
layout(binding = 0) uniform A { vec4 v; } a[16];
layout(binding = 0) uniform B { vec4 v; } b[16];
void main() { color = vec4(0.0); for (int i = 0; i < 16; i++) color += a[i].v + b[i].v; }
