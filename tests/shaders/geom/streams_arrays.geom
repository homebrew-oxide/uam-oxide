#version 460
layout(points, invocations = 3) in;
layout(points, max_vertices = 20) out;
layout(location = 0) in vec4 a[];
layout(location = 1) in dvec3 wide[];
layout(stream = 0, location = 0) out vec4 p;
layout(stream = 1, location = 1) out vec4 q[3];
layout(stream = 2, location = 4) out Block { vec2 r; float s; } b;
layout(stream = 3, location = 6, component = 1) out vec3 t;
layout(stream = 1, location = 6, component = 0) out float u;
void main() {
    for (int i = 0; i < 4; i++) {
        p = a[0] + gl_PrimitiveIDIn + gl_InvocationID;
        gl_Position = gl_in[0].gl_Position;
        gl_PointSize = gl_in[0].gl_PointSize;
        gl_Layer = i; gl_ViewportIndex = i & 1; gl_PrimitiveID = i;
        EmitStreamVertex(0);
        q[i % 3] = a[0].wzyx; q[0] = vec4(wide[0], 1.0); u = 2.0;
        EmitStreamVertex(1);
        EndStreamPrimitive(1);
        b.r = a[0].xy; b.s = 3.0;
        EmitStreamVertex(2);
        t = a[0].yzw;
        EmitStreamVertex(3);
        EndPrimitive();
    }
}
