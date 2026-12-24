#version 460
layout(location = 1) in vec4 a[3];
int many = 40;
void main() { gl_Position = a[many] + a[1]; }
