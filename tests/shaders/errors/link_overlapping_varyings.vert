#version 460
layout(location = 0) out vec4 a;
layout(location = 0) out ivec4 b;
void main() { gl_Position = a = vec4(1.0); b = ivec4(1); }
