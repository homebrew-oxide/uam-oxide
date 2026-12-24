//: 0:4(1): error: buffer variables cannot be declared outside interface blocks
//: 0:4(24): error: cannot initialize buffer variable outside
#version 460
buffer float outside = 1.0;
layout(location = 0) out vec4 color;
void main() { color = vec4(1.0); }
