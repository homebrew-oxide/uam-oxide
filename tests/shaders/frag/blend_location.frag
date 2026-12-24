#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(location = 1) out vec4 color;
layout(blend_support_multiply) out;
layout(blend_support_hsl_hue) out;
void main() { color = a; }
