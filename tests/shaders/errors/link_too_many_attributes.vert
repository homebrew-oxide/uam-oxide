#version 460
in mat4 a; in mat4 b; in mat4 c; in mat4 d; in vec4 e;
void main() { gl_Position = (a + b + c + d) * e; }
