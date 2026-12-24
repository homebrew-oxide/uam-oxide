#version 460
layout(quads, fractional_even_spacing, cw, point_mode) in;
layout(location = 0) in vec4 c[];
layout(location = 1) in mat2 m[];
layout(location = 3) in dvec4 w[];
layout(location = 7) patch in vec4 p[3];
layout(location = 15) patch in dvec3 q;
layout(location = 17) patch in Block { float r; vec4 s[2]; };
layout(location = 21, component = 1) patch in vec2 u;
layout(location = 0) out vec4 o;
layout(location = 1) out dvec3 v[2];
void main() {
    int i = gl_PrimitiveID & 1;
    gl_Position = gl_in[i].gl_Position * gl_TessCoord.x + gl_in[gl_PatchVerticesIn - 1].gl_Position;
    o = c[i] + m[i][i].xyxy + p[i] + p[2] + r + s[i] + u.xyxy + vec4(w[i]) + gl_TessLevelOuter[i] + gl_TessLevelInner[1];
    v[i] = q.zyx + w[1].xyz;
    gl_PointSize = gl_in[1].gl_PointSize;
}
