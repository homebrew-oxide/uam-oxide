#version 460
layout(location = 12) in vec4 a[6];
void main() { gl_Position = a[gl_VertexID]; }
