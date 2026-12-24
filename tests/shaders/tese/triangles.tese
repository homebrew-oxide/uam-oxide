#version 460
layout(triangles, equal_spacing, ccw) in;
layout(location = 0) in vec3 normal[];
layout(location = 1) in vec2 uv[];
layout(location = 2) patch in vec4 patch_color;
layout(location = 0) out vec3 out_normal;
layout(location = 1) out vec4 out_color;
layout(std140, binding = 0) uniform Camera { mat4 view_projection; };
vec3 blend(vec3 a, vec3 b, vec3 c) { return gl_TessCoord.x * a + gl_TessCoord.y * b + gl_TessCoord.z * c; }
void main() {
    out_normal = normalize(blend(normal[0], normal[1], normal[2]));
    out_color = patch_color * vec4(uv[0] * gl_TessCoord.xy, uv[1]);
    vec3 p = blend(gl_in[0].gl_Position.xyz, gl_in[1].gl_Position.xyz, gl_in[2].gl_Position.xyz);
    gl_Position = view_projection * vec4(p + out_normal * 0.1, 1.0);
}
