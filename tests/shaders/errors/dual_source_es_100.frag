#version 100
#extension GL_EXT_blend_func_extended : enable
precision mediump float;
varying vec4 v;
void main() { gl_FragColor = v; gl_SecondaryFragColorEXT = v.wzyx; }
