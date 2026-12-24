//: 0:5(1): warning: pragma `invariant(all)' not supported in GLSL 1.10 (GLSL ES 1.00 or GLSL 1.20 required)
//: 0:7(9): warning: Float suffixes are invalid in GLSL 1.10
//: 0:9(9): error: syntax error, unexpected ';'
#version 110
#pragma STDGL invariant(all)
#pragma warning(off)
int a = 1.0f;
#pragma warning(on)
int b = ;
