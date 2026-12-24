//: 0:5(6): error: GL_ARB_arrays_of_arrays or GLSL 4.30 required for defining arrays of arrays.
//: 0:6(6): error: GL_ARB_arrays_of_arrays or GLSL 4.30 required for defining arrays of arrays.
//: 0:7(9): error: syntax error, unexpected ';'
#version 420
int a[2][3];
int b[][];
int c = ;
