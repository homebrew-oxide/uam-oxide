#version 460
layout(location = 2) out A { vec4 a; } x;
layout(location = 2) out B { vec4 b; vec4 c; } y;
void main() { gl_Position = vec4(1.0); x.a = vec4(1.0); y.b = vec4(1.0); }
