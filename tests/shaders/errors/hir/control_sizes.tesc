//: 0:4(1): error: tessellation control shader output size contradicts previously declared layout (size is 4, but layout requires a size of 3)
#version 460
layout(vertices = 3) out;
out float a[4];
out float b[];
out float c[3];
void main() { a[gl_InvocationID] = 1.0; }
