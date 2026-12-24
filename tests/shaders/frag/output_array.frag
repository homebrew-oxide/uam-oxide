#version 460
layout(location = 0) in vec4 c;
layout(location = 1) flat in int n;
layout(location = 0) out vec4 o[4];
void main() { for (int i = 0; i < 4; i++) o[i] = c; o[n] = c.wzyx; o[2] += o[1]; }
