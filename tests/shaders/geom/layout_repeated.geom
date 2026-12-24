#version 460
layout(points, invocations = 2) in;
layout(invocations = 1 + 1) in;
layout(points, max_vertices = 1) out;
layout(max_vertices = 1) out;
void main() {
    gl_Position = gl_in[0].gl_Position + float(gl_InvocationID);
    EmitVertex();
}
