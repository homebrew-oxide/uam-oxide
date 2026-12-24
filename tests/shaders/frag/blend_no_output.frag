#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(blend_support_multiply) out;
void main() { if (a.x > 0.5) discard; }
