#version 460
layout(std140, binding = 0) uniform A {
    layout(binding = 1) float bound;
    layout(location = 1) float located;
    layout(std430) float packed_member;
    layout(index = 1) float indexed;
};
layout(binding = 1) uniform B { flat float interpolated; };
layout(binding = 2) uniform C { centroid float auxiliary; };
layout(binding = 3) uniform D { const float constant; };
in E { layout(row_major) mat2 rows; layout(std140) vec4 packed_input; layout(offset = 4) vec4 offset_input; layout(align = 4) vec4 align_input; } e;
layout(std430, binding = 7) uniform F { float n; };
layout(location = 0) uniform H { float located_block; };
void main() {}
