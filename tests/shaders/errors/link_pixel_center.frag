#version 460
layout(location = 0) out vec4 color;
layout(pixel_center_integer) in vec4 gl_FragCoord;
void main() { color = gl_FragCoord; }
