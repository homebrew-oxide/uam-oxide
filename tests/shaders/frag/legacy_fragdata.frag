#version 130
in vec4 c;
void main() { gl_FragData[0] = c; gl_FragData[2] = c.wzyx; }
