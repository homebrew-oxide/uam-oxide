//: 0:4(12): error: only precision qualifiers may be applied to structure members
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
struct S { const int a; };
int b = ;
