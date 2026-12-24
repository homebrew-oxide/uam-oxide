//: 0:5(22): error: unsized input block arrays not allowed in fragment shader
//: 0:6(49): error: unsized uniform block arrays not allowed in fragment shader
//: 0:6(49): error: layout(binding = 0) for 0 UBOs exceeds the maximum number of UBO binding points (16)
#version 460
in Input { vec4 a; } inputs[];
layout(binding = 0) uniform Uniform { vec4 a; } uniforms[];
layout(location = 0) out vec4 color;
void main() { color = inputs[0].a; }
