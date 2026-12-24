#version 120
varying vec4 gl_TexCoord[];
void main() { gl_Position = gl_Vertex; gl_TexCoord[8] = gl_Vertex; int i = 1; gl_TexCoord[i] = gl_Vertex; }
