//: 0:4(1): error: #version 140 / GL_ARB_uniform_buffer_object required for defining uniform blocks
//: 0:5(1): error: syntax error, unexpected NEW_IDENTIFIER, expecting $end
#version 130
uniform A { int a; };
buffer B { int b; };
int c = ;
