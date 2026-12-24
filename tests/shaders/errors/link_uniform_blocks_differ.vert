#version 460
layout(binding = 0) uniform A { vec4 a; } one;
layout(binding = 1) buffer A { vec4 a; vec4 b; } two;
void main() { gl_Position = one.a + two.b; }
