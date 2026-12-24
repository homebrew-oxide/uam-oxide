//: 0:4(1): error: memory qualifiers can only be used in the declaration of shader storage blocks
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
coherent uniform A { int a; };
int b = ;
