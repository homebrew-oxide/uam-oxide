#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color;
void main() {
    color = a * gl_DepthRange.near + gl_DepthRange.far;
    color.x += gl_DepthRange.diff + float(gl_NumSamples);
}
