//: 0:3(24): error: unsized output block arrays not allowed in vertex shader
#version 460
out Output { vec4 a; } outputs[];
void main() { gl_Position = vec4(1.0); }
