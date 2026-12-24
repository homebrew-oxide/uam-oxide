#version 460
layout(triangles_adjacency) in;
layout(line_strip, max_vertices = 8) out;
layout(location = 0) in vec4 a[][2];
layout(location = 2) flat in dmat2 d[];
in gl_PerVertex { vec4 gl_Position; float gl_ClipDistance[3]; float gl_CullDistance[1]; } gl_in[];
struct S { vec4 x; vec2 y[3]; };
layout(location = 6) in S s[];
layout(location = 0) out vec4 o;
layout(location = 1) flat out dmat2 e;
out float gl_ClipDistance[3];
void main() {
    for (int i = 0; i < gl_in.length(); i++) {
        gl_Position = gl_in[i].gl_Position;
        for (int j = 0; j < 3; j++) gl_ClipDistance[j] = gl_in[i].gl_ClipDistance[j] + gl_in[5 - i].gl_CullDistance[0];
        o = a[i][i & 1] + a[0][1] + s[i].x + s[2].y[i % 3].xyxy;
        e = d[i]; e[1][i & 1] = d[3][i & 1].y;
        EmitVertex();
    }
}
