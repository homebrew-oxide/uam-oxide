#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(blend_support_screen) out;
void main() { gl_FragDepth = a.x; }
