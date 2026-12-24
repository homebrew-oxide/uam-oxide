#version 460
layout(packed, binding = 0) uniform A { vec4 a; } one;
layout(binding = 1) buffer A { vec2 a; } two;
void main() { gl_Position = two.a.xyxy; }
