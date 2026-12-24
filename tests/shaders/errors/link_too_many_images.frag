#version 460
layout(location = 0) out vec4 color;
layout(binding = 0, rgba8) readonly uniform image2D a[8];
layout(binding = 0, rgba8) readonly uniform image2D b[8];
void main() { color = vec4(0.0); for (int i = 0; i < 8; i++) color += imageLoad(a[i], ivec2(0)) + imageLoad(b[i], ivec2(0)); }
