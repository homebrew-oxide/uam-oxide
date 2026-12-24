#version 460
layout(location = 0) out vec4 color;
in vec4 a[40];
void main() { color = a[0] + a[39]; }
