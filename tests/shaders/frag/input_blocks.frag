#version 460
in A { vec4 a; vec2 b[3]; } one;
in B { vec4 a; mat2 m; } two[2];
in C { vec3 loose; };
in D { vec2 x; } three[2][2];
layout(location = 0) out vec4 color;
layout(location = 30) flat in int i;
void main() {
    color = one.a + one.b[i].xyxy + two[1].a + two[i].m[1].xyxy;
    color += loose.xyzz + three[1][i].x.xyxy;
}
