#version 130
varying vec4 gl_TexCoord[20];
out float gl_FragDepth;
void main() { gl_FragColor = gl_TexCoord[0]; }
