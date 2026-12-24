//: 0:10(1): error: duplicate "precise" qualifier
//: 0:11(1): error: duplicate "invariant" qualifier
//: 0:12(1): error: duplicate interpolation qualifier
//: 0:13(1): error: duplicate auxiliary storage qualifier (centroid or sample)
//: 0:14(1): error: duplicate storage qualifier
//: 0:15(1): error: duplicate precision qualifier
//: 0:16(1): error: invariant qualifiers cannot be used with shader inputs
//: 0:17(9): error: syntax error, unexpected ';'
#version 460
precise precise int a;
invariant invariant out vec4 b;
flat smooth in vec4 c;
centroid sample in vec4 d;
uniform uniform int e;
highp highp int f;
invariant in vec4 g;
int h = ;
