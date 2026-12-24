//: 0:8(6): error: function `returned' return type contains an array
//: 0:10(7): error: function `twice' redeclared
//: 0:14(40): warning: sampler arrays indexed with non-constant expressions will be forbidden in GLSL 3.00 and later
#version 100
precision mediump float;
varying vec4 v;
struct List { float x[2]; };
List returned();
float twice(float x);
float twice(float x);
float twice(float x) { return x; }
uniform sampler2D many[2];
uniform int which;
void main() { gl_FragColor = texture2D(many[which], v.xy); }
