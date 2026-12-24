#version 460
layout(location = 1) out vec2 a;
layout(location = 1, component = 2) out vec2 b;
out vec4 c;
void main() { a = vec2(1.0); b = vec2(2.0); c = vec4(3.0); }
