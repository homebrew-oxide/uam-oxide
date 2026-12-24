#version 460
layout(location = 0) smooth in vec4 a;
layout(location = 1) flat in vec4 b;
layout(location = 2) noperspective in vec4 c;
layout(location = 3) centroid in vec4 d;
layout(location = 4) sample in vec4 e;
layout(location = 5) noperspective centroid in vec2 f;
layout(location = 6) noperspective sample in vec2 g;
layout(location = 7) in vec4 list[3];
layout(location = 0) out vec4 o;
void main() {
    o = a + b * c - d / e + vec4(f, g);
    o += interpolateAtCentroid(a) + interpolateAtSample(c, 3) + interpolateAtOffset(a.xy, vec2(0.25, -0.25)).xyxy;
    o += interpolateAtSample(list[gl_SampleID & 1], gl_SampleID) + interpolateAtOffset(d.y, c.xy) + interpolateAtCentroid(c.zw).yxyx;
}
