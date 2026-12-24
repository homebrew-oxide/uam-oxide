#version 460
out vec4 gl_Position;
out gl_PerVertex { vec4 gl_Position; float gl_PointSize; };
out gl_PerVertex { vec4 gl_Position; };
out float gl_ClipDistance[4];
void main() { gl_Position = vec4(1.0); }
