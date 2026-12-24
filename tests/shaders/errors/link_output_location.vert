#version 460
layout(location = 100) out vec4 a;
layout(location = 101) out vec4 b;
void main() { gl_Position = a = b = vec4(1.0); }
