#version 460
layout(packed, binding = 0) uniform A { vec4 x; } a[2][2][2];
layout(packed, binding = 8) uniform B { vec4 x; } b[2][2];
layout(packed, binding = 12) uniform C { vec4 x[4]; } c[2];
void main() {
    gl_Position = a[1][gl_VertexID][1].x + a[0][1][0].x + b[1][1].x + c[gl_VertexID].x[2];
}
