#version 100
#extension GL_EXT_blend_func_extended : enable
precision mediump float;
varying vec4 v;
void main() { gl_FragData[0] = v; gl_SecondaryFragDataEXT[0] = v.wzyx; }
