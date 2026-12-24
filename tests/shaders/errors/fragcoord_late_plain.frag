#version 460
layout(location = 0) out vec4 color;
void main() { color = gl_FragCoord; }
in vec4 gl_FragCoord;
