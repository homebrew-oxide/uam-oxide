#version 460
layout(triangles, invocations = 3) in;
layout(points, max_vertices = 4) out;
layout(location = 0) in vec4 v[];
layout(location = 0) out vec4 w;
layout(std140, binding = 8) uniform Input { int stop; int n; };
void main() {
    int one = 2;
    while (true) { one = 1; if (stop < 1) break; }
    // The number of the vertex is constant, but only the code generator can tell.
    w = v[one] + v[one + 1] + v[n] + v[gl_InvocationID] + gl_in[one].gl_Position;
    gl_Position = gl_in[n].gl_Position;
    gl_Layer = gl_PrimitiveIDIn;
    gl_ViewportIndex = n;
    EmitVertex();
    EndPrimitive();
}
