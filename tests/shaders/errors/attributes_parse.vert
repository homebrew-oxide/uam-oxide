#version 460
varying in vec4 varying_in;
varying out vec4 varying_out;
invariant in vec4 invariant_attribute;
in Input { vec4 v; } not_allowed;
in gl_PerVertex { vec4 gl_Position; };
void main() {}
