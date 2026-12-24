//: 0:4(1): error: the "binding" qualifier only applies to uniforms and shader storage buffer objects
//: 0:5(15): error: the "binding" qualifier only applies to uniforms and shader storage buffer objects
#version 460
layout(binding = 1, location = 0) out vec4 color;
void main() { layout(binding = 2) float x; color = vec4(1.0); }
