#version 460
layout(location = 0) out vec4 o;
void main() { o = vec4(gl_DepthRange.near, gl_DepthRange.far, gl_DepthRange.diff, float(gl_MaxDrawBuffers)); }
