#version 460
layout(lines_adjacency) in;
layout(points, max_vertices = 8) out;
layout(stream = 0, location = 0) out vec4 first;
layout(stream = 1, location = 1) out vec4 second;
void main() {
    for (int i = 0; i < 4; i++) {
        first = gl_in[i].gl_Position;
        gl_PointSize = 1.0;
        EmitStreamVertex(0);
        EndStreamPrimitive(0);
        second = first * 2.0;
        EmitStreamVertex(1);
        EndStreamPrimitive(1);
    }
}
