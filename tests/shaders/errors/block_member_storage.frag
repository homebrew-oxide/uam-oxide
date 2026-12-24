#version 460
layout(std430, binding = 8) buffer I { uniform float wrong; };
void main() {}
