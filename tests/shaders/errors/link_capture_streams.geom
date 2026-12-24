#version 460
layout(points) in;
layout(points, max_vertices = 2) out;
layout(stream = 0, xfb_buffer = 0, xfb_offset = 0) out vec4 a;
layout(stream = 1, xfb_buffer = 0, xfb_offset = 16) out vec4 b;
void main() {
    a = vec4(0.0);
    EmitStreamVertex(0);
    b = vec4(1.0);
    EmitStreamVertex(1);
}
