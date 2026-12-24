//: 0:12(10): error: uniform block array index must be constant
//: 0:12(24): error: shader storage block array index must be constant
//: 0:12(48): error: sampler arrays indexed with non-constant expressions are forbidden in GLSL 1.30 and later
#version 330
#extension GL_ARB_shader_storage_buffer_object : enable
uniform Block { vec4 a; } blocks[3];
buffer Storage { vec4 a; } storages[3];
uniform sampler2D samplers[3];
uniform int i;
out vec4 color;
void main() {
    color = blocks[i].a + storages[i].a + texture(samplers[i], vec2(0.0));
}
