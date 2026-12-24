#version 460
out float gl_ClipDistance[6];
out float gl_CullDistance[4];
void main() { gl_Position = vec4(1.0); gl_ClipDistance[5] = 1.0; gl_CullDistance[3] = 1.0; }
