#version 460
layout(location = 0) out vec4 color;
struct Holder { sampler2D s; };
uniform float taken;
layout(std140, binding = 0) uniform A {
    sampler2D opaque;
    Holder opaque_struct;
    layout(offset = 4) vec4 misaligned;
    layout(offset = 0) float overlapping;
    layout(align = 3) float odd_align;
    layout(align = 32) float aligned;
    layout(offset = 100) mat4 matrix_offset;
};
layout(binding = 1) uniform B { float taken; };
layout(binding = 2) uniform A { float other; };
layout(binding = 4) uniform D { float inside; } d[];
layout(binding = 5) uniform E { float inside; } e[2][2];
layout(shared, binding = 6) uniform F { layout(offset = 16) float shared_offset; layout(align = 16) float shared_align; };
layout(align = 3, binding = 7) uniform G { float inside; };
layout(binding = 1.0) uniform H { float inside_h; };
layout(row_major) uniform I { float no_binding; };
layout(std430, binding = 3) readonly writeonly buffer J { float both; };
layout(std430, binding = 4) buffer K { float unsized_first[]; float after; };
layout(std430, binding = 5) buffer L { readonly writeonly float member_both; };
layout(std430, binding = 6) buffer M { float m; } m[];
layout(binding = 200) uniform N { float n; } n[2];
layout(binding = 200) buffer O { float o; } o[2];
in P { vec4 p; int integer; } p;
layout(location = 0) in Q { vec4 q; layout(location = 3) vec4 r; } q;
in R { layout(location = 1) vec4 first; vec4 second; } r;
layout(std140, binding = 9) uniform S { layout(offset = 1.5) float fraction; layout(offset = -4) float negative; };
void main() {
    color = vec4(1.0);
}
