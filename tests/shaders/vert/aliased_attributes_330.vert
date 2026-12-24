#version 330
layout(location = 0) in mat4 a;
layout(location = 2) in vec4 b;
void main() { gl_Position = a * b; }
