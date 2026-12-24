#version 460
layout(location = 0) out vec4 color;
layout(location = 0) uniform vec4 a;
layout(location = 0) uniform vec4 b;
void main() { color = a + b; }
