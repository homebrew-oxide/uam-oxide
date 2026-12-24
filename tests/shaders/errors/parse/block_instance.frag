//: 0:4(1): error: interface blocks with an instance name are not allowed in GLSL 1.40 (GLSL 1.50 or GLSL ES 3.00 required)
//: 0:5(9): error: syntax error, unexpected ';'
#version 140
uniform A { int a; } b;
int c = ;
