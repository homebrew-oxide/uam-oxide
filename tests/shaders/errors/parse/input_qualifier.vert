//: 0:4(1): error: invalid input layout qualifier used
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
layout(std140) in vec4 a;
int b = ;
