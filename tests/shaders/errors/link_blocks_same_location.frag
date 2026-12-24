#version 460
layout(location = 2) in A { vec4 a; } x;
layout(location = 2) in B { vec2 b; } y;
layout(location = 0) out vec4 color;
void main() { color = x.a + y.b.xyxy; }
