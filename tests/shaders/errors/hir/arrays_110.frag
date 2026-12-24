//: 0:10(21): error: cannot initialize uniform tint in GLSL 1.10 (GLSL 1.20 required)
//: 0:11(17): error: arrays cannot be out or inout parameters in GLSL 1.10 (GLSL 1.20 or GLSL ES 1.00 required)
//: 0:15(6): warning: `b' used uninitialized
//: 0:15(2): error: whole array assignment forbidden in GLSL 1.10 (GLSL 1.20 or GLSL ES 3.00 required)
//: 0:16(22): warning: `b' used uninitialized
//: 0:16(6): error: second and third operands of ?: operator cannot be arrays in GLSL 1.10 (GLSL 1.20 or GLSL ES 3.00 required)
//: 0:16(2): error: whole array assignment forbidden in GLSL 1.10 (GLSL 1.20 or GLSL ES 3.00 required)
#version 110
varying vec4 v;
uniform vec4 tint = vec4(1.0);
void change(out float x[2]) {}
void main() {
    float a[2];
    float b[2];
    a = b;
    a = v.x > 0.0 ? a : b;
    change(a);
    gl_FragColor = v * tint;
}
