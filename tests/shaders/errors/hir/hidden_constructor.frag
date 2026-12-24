//: 0:10(16): error: no function with name 'S'
//: 0:10(16): error: type mismatch
//: 0:10(11): error: cannot construct `vec4' from a non-numeric data type
//: 0:11(10): warning: `T' used uninitialized
#version 460
layout(location = 0) out vec4 color;
struct S { float x; };
void main() {
    float S = S(1.0).x;
    vec4 T = vec4(S(2.0).x);
    color = T;
}
