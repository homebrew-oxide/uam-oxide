//: 0:9(8): error: duplicate precise qualifier
//: 0:9(31): error: duplicate in/out/inout qualifier
//: 0:9(45): error: in/out/inout must come after const or precise
//: 0:9(61): error: duplicate precision qualifier
//: 0:9(80): error: precision qualifiers must come last
//: 0:10(9): error: syntax error, unexpected ';'
#version 330
#extension GL_ARB_gpu_shader5 : enable
void f(precise precise int a, in out int b, in const int c, highp highp int d, lowp in int e);
int a = ;
