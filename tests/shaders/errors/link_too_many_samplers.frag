#version 460
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D a[30];
layout(binding = 0) uniform sampler2D b[30];
void main() { color = vec4(0.0); for (int i = 0; i < 30; i++) color += texture(a[i], vec2(0.0)) + texture(b[i], vec2(0.0)); }
