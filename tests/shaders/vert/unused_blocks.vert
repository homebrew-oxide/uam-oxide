#version 460
layout(packed, binding = 0) uniform A { vec4 x; };
layout(packed, binding = 1) uniform B { vec4 y; } b[2];
layout(packed, binding = 3) buffer C { vec4 z; vec4 w[]; } c[2];
layout(std140, binding = 5) uniform D { vec4 v; } d[2];
void main() { gl_Position = vec4(1.0); }
