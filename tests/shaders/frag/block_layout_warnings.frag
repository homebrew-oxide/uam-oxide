#version 130
#extension GL_ARB_uniform_buffer_object : warn
#extension GL_ARB_shader_storage_buffer_object : warn
#extension GL_ARB_shading_language_420pack : warn
layout(std140, binding = 0) uniform Uniforms { layout(row_major) mat4 a; };
layout(std140, binding = 0) buffer Storage { mat4 b; };
void main() { gl_FragColor = (a * b)[0]; }
