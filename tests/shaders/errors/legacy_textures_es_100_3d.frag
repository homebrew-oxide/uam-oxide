#version 100
#extension GL_OES_texture_3D : enable
precision mediump float;
uniform mediump sampler3D c;
varying vec4 v;
void main() { gl_FragColor = texture3D(c, v.xyz) + texture3D(c, v.xyz, 0.5) + texture3DProj(c, v); }
