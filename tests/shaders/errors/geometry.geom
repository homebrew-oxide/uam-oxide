#version 460
in vec4 before[4];
in vec4 not_array;
in vec4 unsized[];
layout(triangles) in;
in vec4 sized[2];
in vec4 sized_right[3];
in Block { vec4 v; } block;
in Block2 { vec4 v; } block2[2];
layout(max_vertices = 100000) out;
layout(max_vertices = 4) out;
layout(points) out;
layout(invocations = 100) in;
layout(stream = 9) out vec4 streamed;
layout(stream = 1) out Streams { layout(stream = 2) vec4 v; } streams;
patch in vec4 patch_in;
patch out vec4 patch_out;
layout(xfb_buffer = 9) out vec4 captured;
layout(xfb_buffer = 0, xfb_offset = 3) out vec4 captured2;
layout(xfb_buffer = 0, xfb_offset = 4) out double captured3;
layout(xfb_offset = 0) out float captured4[];
layout(xfb_buffer = 1) out Captured { layout(xfb_buffer = 2) vec4 v; } captured_block;
layout(xfb_buffer = 0, xfb_stride = 3) out;
layout(xfb_buffer = 0, xfb_stride = 1000000) out;
out vec4 nested[2][2];
out bool flag;
void main() {
    vec4 v = unsized[4] + sized[5];
    int i = unsized.length() + gl_in.length();
    v = gl_in[7].gl_Position;
    EmitStreamVertex(i);
    EmitVertex(1);
}
