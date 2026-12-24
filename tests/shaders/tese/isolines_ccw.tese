#version 460
layout(isolines, fractional_odd_spacing, ccw) in;
layout(location = 0) in vec4 c[];
out gl_PerVertex { vec4 gl_Position; float gl_ClipDistance[2]; };
void main() { gl_Position = mix(c[0], c[1], gl_TessCoord.y); gl_ClipDistance[0] = 1.0; gl_ClipDistance[1] = c[1].x; }
