#version 460
layout(triangles) in;
in vec4 not_array;
in vec4 wrong_size[3];
patch out vec4 patch_out;
patch in vec4 patch_in;
void main() { gl_Position = gl_in[40].gl_Position; }
