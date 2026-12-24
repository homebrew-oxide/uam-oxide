#version 100
precision mediump float;
uniform sampler2D tex[4];
varying float i;
void main() { gl_FragColor = texture2D(tex[int(i)], vec2(0.5)); }
