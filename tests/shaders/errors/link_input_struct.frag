#version 460
layout(location = 0) out vec4 color;
struct Pair { vec4 a; vec4 b; };
layout(location = 0) in Pair pair;
layout(location = 1, component = 1) in float c;
void main() { color = pair.a + pair.b + c; }
