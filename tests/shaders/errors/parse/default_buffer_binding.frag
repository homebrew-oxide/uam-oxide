//: 0:4(1): error: binding qualifier cannot be set for default layout
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
layout(binding = 1) buffer;
int a = ;
