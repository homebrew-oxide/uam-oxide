//: 0:4(1): error: `out' interface block is not allowed for a fragment shader
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
out A { int a; };
int b = ;
