#version 460
layout(triangles) in;
layout(quads, fractional_even_spacing, cw, point_mode) in;
layout(equal_spacing, ccw) in;
void main() { gl_Position = vec4(1.0); }
