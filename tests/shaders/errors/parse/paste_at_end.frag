//: 0:5(11): preprocessor error: '##' cannot appear at either end of a macro expansion
//:
#version 460
#define A(x) x ##
int a = A(1);
