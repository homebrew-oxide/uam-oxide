#version 300 es
precision mediump float;
#undef __VERSION__
#undef GL_ES
#undef name__twice
#define name__twice
#define same 1
#define same 2
out vec4 color;
void main() { color = vec4(1.0); }
