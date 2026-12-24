#version 460
layout(location = 0) in vec4 c;
layout(location = 0, index = 0) out vec4 a;
layout(location = 0, index = 1) out vec4 b;
void main() { a = c; b = 1.0 - c; }
