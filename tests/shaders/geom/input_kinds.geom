#version 460
layout(triangles, invocations = 3) in;
layout(line_strip, max_vertices = 7) out;
struct S { vec4 x; vec2 y; };
in vec4 a[];
in B { vec3 n; flat int i; } b[];
in mat2 m[3];
in S s[];
out S t;
out vec4 c[2];
layout(stream = 0) out vec3 d;
void main() {
    for (int i = 0; i < a.length(); i++) {
        gl_Position = gl_in[i].gl_Position + a[i] + vec4(b[i].n, float(b[i].i)) + s[i].x;
        t = s[i];
        c[i & 1] = a[2] + m[i][1].xyxy;
        d = b[0].n;
        gl_Layer = i;
        gl_PrimitiveID = gl_PrimitiveIDIn;
        EmitVertex();
    }
    EndPrimitive();
}
