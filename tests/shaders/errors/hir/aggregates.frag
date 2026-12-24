//: 0:17(14): error: type of C-style initializer unknown
//: 0:17(12): error: type error in vector constructor: expected: float, found error
//: 0:18(13): error: aggregates can only initialize vectors, matrices, arrays, and structs
//: 0:19(12): error: insufficient parameters in constructor for `Pair'
//: 0:20(12): error: too many parameters in constructor for `Pair'
//: 0:21(15): error: type error in array constructor: expected: float, found vec2
//: 0:22(28): error: vector constructor must have 2 parameters
//: 0:22(12): error: type error in matrix constructor: expected: vec2, found error
//: 0:23(12): error: aggregates can only initialize vectors, matrices, arrays, and structs
//: 0:24(16): error: array constructor must have exactly 2 parameters
//: 0:25(28): warning: `a' used uninitialized
//: 0:25(31): warning: `b' used uninitialized
//: 0:25(34): warning: `c' used uninitialized
#version 460
layout(location = 0) out vec4 color;
struct Pair { float a; int b; };
vec2 a = { { 1.0 }, 1.0 };
float b = { 1.0 };
Pair c = { 1.0 };
Pair d = { 1.0, 2, 3 };
float e[] = { 1.0, 2.0, vec2(1.0) };
mat2 f = { { 1.0, 2.0 }, { 3.0 } };
bool g = { true, false };
float h[2] = { 1.0 };
void main() { color = vec4(a, b, c.a); }
