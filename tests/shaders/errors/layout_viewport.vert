#version 460
#extension GL_NV_viewport_array2 : warn
layout(viewport_relative) out highp int gl_Layer;
layout(viewport_relative) out vec4 other;
void main() { gl_Position = vec4(1.0); gl_Layer = 1; }
