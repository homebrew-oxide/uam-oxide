#version 460
layout(early_fragment_tests) in;
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 a;
layout(location = 1) out ivec4 b;
layout(location = 3) out uvec2 d;
layout(location = 5) out float e;
void main() { a = c; b = ivec4(c); d = uvec2(c.zw); e = c.x + c.y; }
