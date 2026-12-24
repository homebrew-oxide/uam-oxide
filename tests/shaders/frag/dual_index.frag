#version 460
layout(location = 0) in vec4 a;
layout(location = 0, index = 0) out vec4 first;
layout(location = 0, index = 1) out vec4 second;
void main() { first = a; second.xy = a.zw; second.z = first.x; second.w = 1.0; if (a.x > 0.5) second = first.yxwz; }
