//: 0:5(1): warning: #version 430 / GL_ARB_shader_storage_buffer_object required for defining shader storage blocks
//: 0:6(9): error: syntax error, unexpected ';'
#version 420
#extension GL_ARB_shader_storage_buffer_object : warn
buffer A { int a; };
int b = ;
