#version 310 es
precision mediump float;
layout(location = 0) in vec4 attribute_array[2];
layout(location = 2) in struct Member { float a; } struct_attribute;
out struct Array { float a[2]; } array_inside;
out Array array_of_struct[2];
out float nested_output[2][2];
layout(rgba8, binding = 0) uniform mediump image2D images[2];
layout(rgba8, binding = 2) uniform mediump image2D no_access;
layout(r32f, binding = 0) uniform mediump image2D fine;
layout(binding = 0, offset = 0) uniform atomic_uint counters;
uniform int a;
void main() { gl_Position = imageLoad(images[a], ivec2(0)); }
