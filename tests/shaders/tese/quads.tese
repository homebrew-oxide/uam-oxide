#version 460
layout(quads, fractional_odd_spacing, cw) in;
layout(location = 0) in Vertex { vec4 color; flat int id; } vin[];
layout(location = 4) patch in Shared { float total; vec4 corners[4]; } common_data;
layout(location = 0) out vec4 color;
void main() {
    vec2 t = gl_TessCoord.xy;
    vec4 a = mix(gl_in[0].gl_Position, gl_in[1].gl_Position, t.x);
    vec4 b = mix(gl_in[3].gl_Position, gl_in[2].gl_Position, t.x);
    gl_Position = mix(a, b, t.y);
    color = vin[gl_PrimitiveID & 3].color * common_data.total + common_data.corners[vin[0].id & 3];
    color.x += gl_TessLevelOuter[2] + gl_TessLevelInner[1] + float(gl_PatchVerticesIn);
    gl_ClipDistance[0] = t.x;
}
