#version 460
layout(location = 0) out vec4 color;
layout(location = 0) uniform vec4 a[80000];
uniform vec4 b[2000];
void main() { color = a[1] + b[1]; }
