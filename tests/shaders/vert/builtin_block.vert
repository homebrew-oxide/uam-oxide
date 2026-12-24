#version 460
out gl_PerVertex { vec4 gl_Position; float gl_PointSize; float gl_ClipDistance[3]; };
void main() { gl_Position = vec4(0.0); gl_PointSize = 2.0; gl_ClipDistance[1] = 1.0; }
