#version 460
layout(location = 0) flat in dvec4 a;
layout(location = 2) flat in dvec3 b[2];
layout(location = 6) flat in double c;
layout(location = 7) flat in dmat3x2 d;
layout(location = 10) flat in dvec2 e;
layout(location = 11, component = 2) flat in double f;
layout(location = 12) flat in int i;
layout(location = 0) out vec4 color;
void main() {
    dvec4 s = a + b[i].xyzx + c + d[i].xyxy + e.yxyx + f;
    s.xz += d[2];
    color = vec4(s + b[1].zzyx);
}
