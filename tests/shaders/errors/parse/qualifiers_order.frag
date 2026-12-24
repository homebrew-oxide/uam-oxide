//: 0:9(1): error: "invariant" must come after "precise"
//: 0:10(1): error: interpolation qualifiers must come after "precise" or "invariant"
//: 0:11(1): error: auxiliary storage qualifiers must come just before storage qualifiers
//: 0:12(1): error: storage qualifiers must come after precise, invariant, interpolation, layout and auxiliary storage qualifiers
//: 0:13(1): error: precision qualifiers must come last
//: 0:14(9): error: syntax error, unexpected ';'
#version 330
#extension GL_ARB_gpu_shader5 : enable
invariant precise out vec4 a;
flat invariant in vec4 b;
centroid flat in vec4 c;
in flat vec4 d;
highp in vec4 e;
int f = ;
