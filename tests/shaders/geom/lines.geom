#version 460
layout(triangles_adjacency) in;
layout(line_strip, max_vertices = 3) out;
layout(location = 0) in vec4 list[][2];
layout(location = 0) out vec4 o;
void main() {
    int count = int(gl_in[0].gl_PointSize);
    for (int i = 0; i < 6; i += 2) {
        if (i > count) break;
        if (list[i][1].x < 0.0) continue;
        o = list[i][i & 1];
        gl_Position = gl_in[i].gl_Position;
        gl_ClipDistance[0] = gl_in[i].gl_ClipDistance[0];
        gl_CullDistance[0] = gl_in[i].gl_CullDistance[1];
        EmitVertex();
    }
    EndPrimitive();
}
