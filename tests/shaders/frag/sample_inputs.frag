#version 460
layout(location = 0) sample in vec4 v;
layout(location = 1) centroid in vec4 w;
layout(location = 2) noperspective in vec4 n[3];
layout(location = 5) flat in int i;
layout(location = 0) out vec4 color;
void main() {
    color = v + w + vec4(gl_SamplePosition, gl_SampleID, gl_NumSamples);
    color += interpolateAtSample(w, i) + interpolateAtCentroid(v) + interpolateAtOffset(n[i], w.xy) + interpolateAtOffset(n[1].zw, vec2(0.25, -0.75)).xyxy;
    color += n[i] + float(gl_SampleMaskIn[0] & 3) + float(gl_PrimitiveID) + float(gl_Layer) + float(gl_ViewportIndex);
}
