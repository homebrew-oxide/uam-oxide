#version 460
layout(location = 0) out vec4 color;
layout(location = 100) in vec4 a;
void main() { color = a; }
