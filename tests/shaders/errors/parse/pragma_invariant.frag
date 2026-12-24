//: 0:3(1): error: pragma `invariant(all)' cannot be used in a fragment shader.
#version 460
#pragma STDGL invariant(all)
void main() {}
