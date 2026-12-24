//: 0:4(1): error: conflicting subroutine qualifiers used
//: 0:5(9): error: syntax error, unexpected ';'
#version 460
subroutine(a) subroutine(b) int c() { return 1; }
int d = ;
