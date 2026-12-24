#version 460
struct S { float a; vec3 b; mat2 c; };
in vec2 v_uv;
in vec3 v_normal;
flat in int v_index;
flat in uvec3 v_ids;
centroid in vec4 v_center;
sample in float v_sample;
noperspective in vec2 v_screen[3];
in S v_struct;
flat in dvec3 v_wide;
flat in dmat2 v_wide_matrix;
layout(location = 4) in vec4 v_fixed;
layout(location = 9, component = 1) in vec2 v_part;
layout(location = 9, component = 3) in float v_other;
in vec4 v_unused;
layout(location = 18) in Block { vec3 a; flat int b; layout(location = 21) vec4 c; } block;
out vec4 color;
out ivec2 number;
void main() {
    color = v_uv.xyxy + v_normal.xyzz + v_center + v_sample + v_screen[v_index].xyxy;
    color += v_struct.b.xyzz + v_struct.c[1].xyxy + vec4(v_wide, 1.0);
    color += vec4(v_wide_matrix[1], v_wide_matrix[0]) + v_fixed + v_part.xyxy + v_other;
    color += block.a.xyzz + block.c + gl_FragCoord;
    number = ivec2(v_ids.xy) + block.b;
}
