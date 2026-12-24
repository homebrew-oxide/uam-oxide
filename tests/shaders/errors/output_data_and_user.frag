#version 130
out vec4 user;
void main() { gl_FragData[1] = vec4(1.0); user = vec4(1.0); }
