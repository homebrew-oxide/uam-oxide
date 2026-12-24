//: 0:4(8): error: qualifier `bindless_sampler` requires ARB_bindless_texture
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
layout(bindless_sampler) uniform sampler2D a;
int b = ;
