#version 310 es
layout(location = 2) in vec4 a;
in vec2 b;
in ivec3 c;
out highp vec4 v;
flat out ivec2 w;
layout(std140, binding = 2) uniform U { mat4 m; } u;
void main() { gl_Position = u.m * a; v = b.xyxy; w = c.xy; }
