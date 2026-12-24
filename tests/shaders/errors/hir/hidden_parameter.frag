//: 0:5(21): error: no function with name 'S'
#version 460
layout(location = 0) out vec4 color;
struct S { float x; };
void use(float S) { S(1.0); }
void use2(S S, float x) { color.x = S.x; }
void main() { color = vec4(1.0); }
