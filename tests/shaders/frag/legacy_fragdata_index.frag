#version 120
varying float f;
void main() { gl_FragData[int(f)] = vec4(1.0); gl_FragData[2] = vec4(2.0); }
