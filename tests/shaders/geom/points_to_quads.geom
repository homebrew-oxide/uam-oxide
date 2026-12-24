#version 460
layout(points, invocations = 4) in;
layout(triangle_strip, max_vertices = 4) out;
layout(location = 0) in Particle { float size; vec4 tint; } particle[];
layout(location = 0) out vec2 corner;
layout(location = 1) flat out vec4 tint;
layout(std140, binding = 3) uniform View { mat4 matrices[4]; };
const vec2 corners[4] = vec2[4](vec2(-1, -1), vec2(1, -1), vec2(-1, 1), vec2(1, 1));
void main() {
    gl_Layer = gl_InvocationID;
    gl_ViewportIndex = gl_PrimitiveIDIn & 7;
    gl_PrimitiveID = gl_PrimitiveIDIn;
    for (int i = 0; i < 4; i++) {
        corner = corners[i];
        tint = particle[0].tint;
        gl_Position = matrices[gl_InvocationID] * (gl_in[0].gl_Position + vec4(corners[i] * particle[0].size, 0.0, 0.0));
        EmitVertex();
    }
}
