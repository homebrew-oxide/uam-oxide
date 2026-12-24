#version 460
layout(location = 1) out vec2 a;
layout(location = 1, component = 2) out ivec2 b;
void main() { a = vec2(1.0); b = ivec2(2); }
