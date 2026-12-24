#version 460
layout(triangles, point_mode) in;
void main() { gl_Position = vec4(gl_TessCoord, 1.0) * gl_in[2].gl_Position; gl_PointSize = gl_in[0].gl_PointSize; }
