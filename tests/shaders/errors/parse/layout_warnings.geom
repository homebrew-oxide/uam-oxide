//: 0:5(8): warning: GL_NV_viewport_array2 layout identifier `viewport_relative' used
//: 0:6(9): error: syntax error, unexpected ';'
#version 460
#extension GL_NV_viewport_array2 : warn
layout(viewport_relative) out int gl_Layer;
int b = ;
