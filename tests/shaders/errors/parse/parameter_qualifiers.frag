//: 0:4(8): error: duplicate const qualifier
//: 0:4(27): error: syntax error, unexpected NEW_IDENTIFIER
#version 330
void f(const const int a, precise int b);
