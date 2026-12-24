//: 0:12(10): error: operator '%' is reserved in GLSL 1.20 (GLSL 1.30 or GLSL ES 3.00 required)
//: 0:13(10): error: bit-wise operations are forbidden in GLSL 1.20 (GLSL 1.30 or GLSL ES 3.00 required)
//: 0:13(10): error: type mismatch
//: 0:14(10): error: bit-wise operations are forbidden in GLSL 1.20 (GLSL 1.30 or GLSL ES 3.00 required)
//: 0:14(10): error: bit-wise operations are forbidden in GLSL 1.20 (GLSL 1.30 or GLSL ES 3.00 required)
//: 0:14(10): error: type mismatch
//: 0:15(10): error: bit-wise operations are forbidden in GLSL 1.20 (GLSL 1.30 or GLSL ES 3.00 required)
#version 120
varying vec4 v;
uniform int i;
void main() {
    int a = i % 2;
    int b = i & 2;
    int c = i << 2;
    int d = ~i;
    gl_FragColor = v;
}
