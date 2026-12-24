//: 0:4(1): error: early_fragment_tests layout qualifier only valid in fragment shader input layout declaration.
#version 460
layout(location = 0) out vec4 color;
layout(early_fragment_tests) uniform float early;
void main() { color = vec4(early); }
