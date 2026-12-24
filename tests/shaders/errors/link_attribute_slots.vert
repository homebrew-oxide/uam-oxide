#version 460
in dvec4 a[7];
in vec4 b[5];
void main() { gl_Position = vec4(a[gl_VertexID]) + b[gl_VertexID]; }
