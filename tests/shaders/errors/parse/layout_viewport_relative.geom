//: 0:4(8): error: qualifier `viewport_relative' requires GL_NV_viewport_array2
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
layout(viewport_relative) out int gl_Layer;
int a = ;
