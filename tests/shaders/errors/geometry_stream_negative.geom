#version 460
layout(points) in;
layout(points, max_vertices = 2) out;
void main() { gl_Position = vec4(1.0); EndStreamPrimitive(-1); }
