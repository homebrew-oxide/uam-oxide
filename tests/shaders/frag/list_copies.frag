#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in int n;
layout(location = 0) out vec4 color;
struct Part { vec3 x; float list[2]; };
struct Whole { Part parts[2]; mat2x3 m; };
layout(std140, binding = 0) uniform Input { Whole whole; layout(row_major) mat3x4 turned; } input_block;
layout(std430, binding = 0) buffer Output { Whole whole[2]; layout(row_major) mat3x4 turned; vec4 v; float rest[]; } output_block;
layout(std140, binding = 1) uniform Many { vec4 x; Part part; } many[2][2];
void main() {
    // Copies between blocks have to be done member for member.
    output_block.whole[0] = input_block.whole;
    output_block.whole[1].parts[n] = output_block.whole[n].parts[1];
    output_block.whole[n].m = input_block.whole.m;
    output_block.turned = input_block.turned;
    output_block.turned[1] = a;
    output_block.turned[n].yz = a.xw;
    output_block.turned[2][n] = 3.0;
    output_block.v[n] = 2.0;
    output_block.v.zx = a.yy;
    output_block.rest[n + 3] = float(output_block.rest.length());
    // What is written to with an index while the shader runs is stored member for member.
    Part parts[2] = input_block.whole.parts;
    parts[n].x = a.xyz;
    parts[n].list[1 - n] = a.w;
    output_block.whole[1].parts = parts;
    output_block.whole[0].parts[1] = parts[n];
    if (input_block.whole.parts[0] == parts[1] || output_block.whole[n].parts[1] != parts[0])
        discard;
    vec4 list[3] = vec4[3](a, a.wzyx, vec4(1.0));
    list[n] = input_block.turned[n];
    int number = 1, outside = 5;
    color = list[number + 1] + vec4[2](a, a.yxwz)[number] + list[n & 1] + many[1][0].x + many[n][1].part.x.xyzz + many[n][n >> 1].x + many[0][1].part.list[n] + vec4(many[1][1].part.x[n]);
    float fixed_list[2] = float[2](a.x, a.y);
    if (outside < 2) color.x = fixed_list[outside];
    color.y += fixed_list[outside - 4];
    color.xy += input_block.turned[2].zx + vec2(input_block.turned[n][1], input_block.whole.m[n][2]);
}
