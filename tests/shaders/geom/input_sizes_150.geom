#version 150
layout(lines_adjacency) in;
layout(triangle_strip, max_vertices = 4) out;
in vec4 a[4];
in vec4 b[];
out vec4 c;
void main() {
    for (int i = 0; i < 4; i++) {
        gl_Position = gl_in[i].gl_Position;
        c = a[i] + b[3 - i];
        EmitVertex();
    }
}
