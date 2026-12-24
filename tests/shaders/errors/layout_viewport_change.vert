#version 460
#extension GL_NV_viewport_array2 : warn
out highp int gl_Layer;
layout(viewport_relative) out highp int gl_Layer;
void main() { gl_Position = vec4(1.0); gl_Layer = 1; }
