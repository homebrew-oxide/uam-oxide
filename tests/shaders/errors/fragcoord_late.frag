#version 460
layout(location = 0) out vec4 color;
void main() { color = gl_FragCoord; gl_FragDepth = 1.0; }
layout(origin_upper_left) in vec4 gl_FragCoord;
layout(depth_less) out float gl_FragDepth;
float gl_FragDepth;
