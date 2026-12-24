//: 0:5(1): error: invalid interface qualifier
//: 0:6(1): error: duplicate patch qualifier
//: 0:7(9): error: syntax error, unexpected ';'
#version 460
centroid out A { int a; } b[];
patch patch out C { int c; };
int d = ;
