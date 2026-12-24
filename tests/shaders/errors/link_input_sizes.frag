#version 460
layout(location = 0) out vec4 color;
layout(location = 0, component = 0) flat in vec2 a;
layout(location = 0, component = 2) flat in double b;
void main() { color = vec4(a, b, b); }
