//: 0:5(32): error: only precision and image qualifiers may be applied to structure members
//: 0:6(9): error: syntax error, unexpected ';'
#version 460
#extension GL_ARB_bindless_texture : enable
struct S { readonly image2D a; const int b; };
int c = ;
