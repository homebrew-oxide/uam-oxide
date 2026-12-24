#version 460
float missing(float x);
layout(location = 0) out vec4 color;
void main() { color = vec4(missing(1.0)); }
