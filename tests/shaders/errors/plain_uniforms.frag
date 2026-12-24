#version 460
struct Light { vec3 position; float power[2]; dmat2 d; };
uniform vec4 tint;
uniform mat3 rotation[2];
uniform Light lights[2];
uniform double scale;
uniform dvec3 wide;
uniform bvec2 flags = bvec2(true, false);
uniform int index;
layout(location = 0) out vec4 color;
void main() {
    color = tint;
    color.xyz *= rotation[index] * lights[index].position;
    color.w += lights[1].power[index] + float(scale * wide.z * lights[index].d[1][0]);
    if (flags.x || flags.y) color.x += 1.0;
}
