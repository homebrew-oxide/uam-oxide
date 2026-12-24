#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 list[3];
layout(location = 4) flat in int number;
layout(location = 0) out vec4 color;
void main() {
    color = interpolateAtCentroid(a) + interpolateAtOffset(a, vec2(0.25)) + interpolateAtSample(a, 1);
    // One component that is chosen while the shader runs.
    color.x += interpolateAtCentroid(a[number]) + interpolateAtOffset(a[number & 3], a.xy);
    color.y += interpolateAtSample(a[number], number) + interpolateAtCentroid(list[number][number]);
    color += interpolateAtOffset(list[number], vec2(0.5)) + interpolateAtCentroid(list[2]);
}
