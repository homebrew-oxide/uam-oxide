#version 460
layout(location = 0) in vec4 a;
layout(location = 1) centroid in vec3 b[3];
layout(location = 4) sample in vec2 c;
layout(location = 5) flat in int i;
layout(location = 6) noperspective in mat3 m;
struct S { vec2 x; vec4 y[2]; };
layout(location = 9) in S s;
layout(location = 12, component = 1) in vec2 part;
layout(location = 12, component = 3) in float rest;
layout(location = 0) out vec4 color;
void main() {
    color = interpolateAtCentroid(a) + interpolateAtSample(a, i) + interpolateAtOffset(a, a.xy);
    color.xyz += interpolateAtCentroid(b[1]) + interpolateAtSample(b[i], 2) + interpolateAtOffset(b[i], vec2(0.25));
    color.x += interpolateAtCentroid(a.z) + interpolateAtOffset(b[2].y, c) + interpolateAtSample(c.y, gl_SampleID);
    color.xyz += interpolateAtCentroid(m[1]) + interpolateAtOffset(m[i], vec2(0.1)) + m[2] + m[i] + b[i];
    color.xy += interpolateAtSample(s.x, 1) + s.x + interpolateAtCentroid(s.y[i]).zw + s.y[1].xy;
    color.xy += interpolateAtOffset(part, c) + interpolateAtSample(rest, i) + part * rest;
}
