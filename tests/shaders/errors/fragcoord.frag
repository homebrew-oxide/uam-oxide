#version 460
layout(location = 0) out vec4 color;
layout(origin_upper_left) in vec4 gl_FragCoord;
in vec4 gl_FragCoord;
layout(pixel_center_integer) in vec4 gl_FragCoord;
layout(depth_less) out float gl_FragDepth;
layout(depth_greater) out float gl_FragDepth;
in vec3 gl_FragCoord;
void main() { color = gl_FragCoord; }
