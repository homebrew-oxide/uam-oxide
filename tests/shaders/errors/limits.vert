#version 460
out float gl_ClipDistance[9];
out float gl_CullDistance[9];
void main() { gl_Position = vec4(1.0); gl_ClipDistance[10] = 1.0; }
