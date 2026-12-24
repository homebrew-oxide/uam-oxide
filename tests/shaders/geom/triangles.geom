#version 460
layout(triangles) in;
layout(triangle_strip, max_vertices = 6) out;
layout(location = 0) in vec4 color[];
layout(location = 0) out vec4 out_color;
layout(location = 1) out vec3 out_normal;
void main() {
    vec3 n = cross(gl_in[1].gl_Position.xyz - gl_in[0].gl_Position.xyz, gl_in[2].gl_Position.xyz - gl_in[0].gl_Position.xyz);
    for (int side = 0; side < 2; ++side) {
        for (int i = 0; i < gl_in.length(); ++i) {
            out_color = color[i];
            out_normal = side == 0 ? n : -n;
            gl_Position = gl_in[i].gl_Position + vec4(0, 0, side, 0);
            EmitVertex();
        }
        EndPrimitive();
    }
}
