//: 0:4(1): error: GL_OES_shader_io_blocks or #version 320 required for using interface blocks
//: 0:5(9): error: syntax error, unexpected ';'
#version 310 es
in A { int a; };
int c = ;
