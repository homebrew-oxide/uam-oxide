//: 0:9(19): error: void functions can only use `return' without a return argument
//: 0:10(18): error: `return' with wrong type int, in function `number' returning float
//: 0:11(17): error: `return' with wrong type vec4, in function `vector' returning vec3
//: 0:12(16): error: `return' with wrong type void, in function `none' returning float
//: 0:13(39): error: `return' with wrong type float, in function `main' returning void
#version 330
out vec4 color;
void nothing() { }
void nothing2() { return nothing(); }
float number() { return 1; }
vec3 vector() { return vec4(1.0); }
float none() { return nothing(); }
void main() { color = vec4(number()); return 1.0; }
