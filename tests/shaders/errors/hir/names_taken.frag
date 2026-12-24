//: 0:9(1): error: name `Taken' already taken in the current scope
//: 0:11(1): error: name `function' already taken in the current scope
//: 0:13(5): error: `twice' redeclared
//: 0:0(0): error: identifier `gl_FragCoord' uses reserved `gl_' prefix
//: 0:0(0): error: Block name `gl_FragCoord' is already used in the scope.
#version 460
layout(location = 0) out vec4 color;
struct Taken { float x; };
float Taken;
void function() {}
float function;
int twice;
int twice;
layout(binding = 0) uniform gl_FragCoord { float a; };
void main() { color = vec4(1.0); }
