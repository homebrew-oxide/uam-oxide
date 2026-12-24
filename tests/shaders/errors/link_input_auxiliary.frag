#version 460
layout(location = 0) out vec4 color;
layout(location = 0, component = 0) in vec2 a;
layout(location = 0, component = 2) centroid in vec2 b;
void main() { color = vec4(a, b); }
