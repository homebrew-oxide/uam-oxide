//: 0:5(11): preprocessor error:
//: Pasting "+" and "1" does not give a valid preprocessing token.
#version 460
#define A(x, y) x ## y
int a = A(+, 1);
