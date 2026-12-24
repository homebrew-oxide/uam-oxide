#version 460
layout(triangles) in;
layout(points, max_vertices = 1) out;
layout(location = 1) in vec4 a[][3];
layout(location = 1) out vec4 b[2];
int nine = 9;
void main() {
    b[nine] = a[0][nine];
    b[1] = a[2][-nine];
    gl_Position = a[1][nine + 1];
    EmitVertex();
}
