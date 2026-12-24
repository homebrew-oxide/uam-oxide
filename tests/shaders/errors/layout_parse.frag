#version 460
layout(row_major) in vec4 not_block_input;
layout(binding = 0) in vec4 bound_input;
layout(early_fragment_tests) in vec4 early_variable;
layout(bindless_sampler) uniform float bindless_float;
layout(bindless_sampler) in vec4 bindless_input;
layout(viewport_relative) out int relative;
layout(triangles) in vec4 primitive;
layout(xfb_offset = 0) in vec4 captured;
layout(stream = 1) out vec4 streamed;
void main() {}
