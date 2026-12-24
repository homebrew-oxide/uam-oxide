#version 120
varying vec4 v;
void main() { gl_FragColor = gl_Color * v + gl_SecondaryColor + vec4(gl_FogFragCoord, gl_PointCoord, gl_FrontFacing ? 1.0 : 0.0); }
