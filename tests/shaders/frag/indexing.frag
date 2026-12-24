#version 460
layout(location = 0) in vec4 c;
layout(location = 1) flat in ivec2 n;
layout(location = 0) out vec4 o;
struct Nested { float x; vec3 y[2]; };
layout(std140, binding = 0) uniform U { vec4 list[16]; mat4 ms[3]; vec2 pairs[4]; Nested nested[2]; } u;
layout(binding = 0) uniform sampler2D textures[4];
void main() {
    vec4 local[6];
    for (int i = 0; i < 6; i++) local[i] = u.list[i + n.x];
    local[n.y] = c;
    local[n.x][n.y] = 2.0;
    mat4 m = u.ms[n.x];
    m[n.y] = c;
    m[1][n.x] += 1.0;
    o = m * local[n.x + 1] + u.ms[1][n.y] + vec4(u.pairs[n.x], c[n.x], u.nested[n.y].y[n.x].z);
    o += texture(textures[n.x], c.xy) + texture(textures[2], c.zw);
    mat3 mm = mat3(m);
    o.xyz += mm[n.y] * u.nested[1].x;
}
