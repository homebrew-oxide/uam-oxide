#version 460
layout(vertices = 4) out;
layout(location = 0) in vec4 a[];
layout(location = 1) in vec3 b[][2];
layout(location = 0) out vec4 c[];
layout(location = 1) out mat2 m[];
layout(location = 3) out dvec4 w[];
layout(location = 15) patch out vec4 p[3];
layout(location = 18) patch out dvec3 q;
layout(location = 20) patch out Block { float r; vec4 s[2]; };
struct S { vec2 x; float y; };
layout(location = 23) patch out S t;
layout(location = 25, component = 1) patch out vec2 u;
void main() {
    int i = gl_InvocationID;
    gl_out[gl_InvocationID].gl_Position = gl_in[i].gl_Position;
    gl_out[gl_InvocationID].gl_PointSize = gl_in[i ^ 1].gl_PointSize;
    c[gl_InvocationID] = a[i] + b[i][i & 1].xyzx + b[gl_PatchVerticesIn - 1][1].xxxx;
    m[gl_InvocationID][i & 1] = a[1].xy;
    w[gl_InvocationID] = dvec4(a[i]);
    w[gl_InvocationID].w = 3.0;
    barrier();
    p[i % 3] = c[(i + 1) & 3] + m[2][1].xyxy + vec4(w[3]);
    p[1].y = float(w[i].z) + c[i][i];
    if (i == 0) {
        q = dvec3(a[0].xyz); q.z = 2.0; r = 3.0; s[i & 1] = a[1]; s[1].x += r; t.x = a[0].xy; t.y = s[0].z; u = t.x;
        gl_TessLevelOuter[i] = 3.0; gl_TessLevelOuter[3] = 4.0; gl_TessLevelInner[1] = gl_TessLevelOuter[2];
        gl_TessLevelInner[0] = float(gl_PrimitiveID);
    }
}
