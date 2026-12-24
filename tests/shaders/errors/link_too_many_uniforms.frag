#version 460
layout(location = 0) out vec4 color;
uniform vec4 v[70000];
void main() { color = v[69999]; }
