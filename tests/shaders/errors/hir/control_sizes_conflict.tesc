//: 0:4(1): error: tessellation control shader output sizes are inconsistent (size is 3, but a previous declaration has size 4)
#version 460
out float a[4];
out float b[3];
void main() { a[gl_InvocationID] = 1.0; }
