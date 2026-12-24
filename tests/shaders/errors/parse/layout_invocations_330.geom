//: 0:4(22): error: GL_ARB_gpu_shader5 invocations qualifier specified
//: 0:5(9): error: syntax error, unexpected ';'
#version 330
layout(invocations = 3) in;
int a = ;
