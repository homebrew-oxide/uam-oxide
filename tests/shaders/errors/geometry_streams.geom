#version 460
layout(points) in;
layout(line_strip, max_vertices = 2) out;
void main() { gl_Position = vec4(1.0); EmitStreamVertex(1); EndStreamPrimitive(1); }
