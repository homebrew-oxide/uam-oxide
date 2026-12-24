#version 460
layout(location = 0) out vec4 color;
float self(float x) { return self(x); }
void main() { color = vec4(self(1.0)); }
