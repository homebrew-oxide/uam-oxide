#version 460
layout(location = 0) in vec4 fine;
struct Plain { float a; };
in bool flag;
in sampler2D sampler_attribute;
in Plain struct_attribute;
flat in vec4 flat_attribute;
centroid in vec4 centroid_attribute;
sample in vec4 sample_attribute;
in vec4 nested[2][2];
in vec4 initialized = vec4(1.0);
out bool bool_output;
out sampler2D sampler_output;
struct Deep { Plain p; };
out Deep struct_output;
out Plain struct_array[2];
out vec4 nested_output[2][2];
attribute vec4 old;
invariant attribute vec4 old_invariant;
out Block { bool b; } block;
void main() {}
