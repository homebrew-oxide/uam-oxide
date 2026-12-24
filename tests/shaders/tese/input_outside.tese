#version 460
layout(quads) in;
layout(location = 0) in vec4 a[][3];
int three = 3;
void main() { gl_Position = a[1][three]; }
