#version 460
out vec4 value[];
void main() { vec4 v = value[5]; value[gl_InvocationID] = v; }
layout(vertices = 3) out;
