#version 460
layout(location = 1) in vec4 a; layout(location = 4) in vec4 b; layout(location = 7) in vec4 c; layout(location = 10) in vec4 d; layout(location = 13) in vec4 e;
in mat4 f;
void main() { gl_Position = f * (a + b + c + d + e); }
