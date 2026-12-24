#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out ivec2 x;
layout(location = 1) out uvec4 y;
layout(location = 2, component = 1) out vec2 z;
layout(location = 3) out float w[3];
void main() { x = ivec2(a.xy); y = uvec4(a); z = a.xy; w[0] = a.x; w[int(a.y)] = a.z; w[2] += x.y; }
