#version 460
out vec4 a[40];
void main() { gl_Position = a[0] = a[39] = vec4(1.0); }
