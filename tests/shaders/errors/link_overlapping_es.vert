#version 300 es
layout(location = 0) in vec4 a;
layout(location = 0) in vec4 b;
void main() { gl_Position = a + b; }
