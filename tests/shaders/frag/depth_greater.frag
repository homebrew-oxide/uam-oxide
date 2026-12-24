#version 460
layout(depth_greater) out float gl_FragDepth;
layout(location = 0) in float z;
void main() { gl_FragDepth = z; }
