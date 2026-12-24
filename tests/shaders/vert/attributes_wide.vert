#version 460
layout(location = 0) in dvec4 a;
layout(location = 2) in dvec3 b[2];
layout(location = 6) in dmat2x3 c;
layout(location = 10) in vec4 d[3];
layout(location = 13) in int i;
layout(location = 14) in mat2 e;
layout(location = 0) out vec4 v[3];
layout(location = 3) flat out dvec4 w;
layout(location = 5) out mat3 m;
layout(location = 8) flat out dvec3 z[2];
void main() {
    gl_Position = vec4(a) + vec4(b[i].xyzz) + vec4(c[i], 1.0) + d[i];
    v[i] = d[1] + float(a.w) + e[i].xyxy;
    v[1].y = float(b[1].z);
    w = a + c[1].xyzx;
    w.y = b[0].y;
    m[i] = d[2].xyz;
    m[1][i] = 3.0;
    z[i] = b[i];
    z[1].z = 2.0;
    gl_InstanceID;
}
