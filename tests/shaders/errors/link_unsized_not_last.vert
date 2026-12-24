#version 460
layout(binding = 0) uniform A { vec4 a[]; vec4 b; };
void main() { gl_Position = b; }
