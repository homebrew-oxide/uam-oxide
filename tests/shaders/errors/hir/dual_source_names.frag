//: 0:4(1): error: identifier `gl_SecondaryFragColorEXT' uses reserved `gl_' prefix
//: 0:0(0): error: Dual source blending requires EXT_blend_func_extended
#version 460
vec4 gl_SecondaryFragColorEXT;
layout(location = 0) out vec4 color;
void main() { color = vec4(1.0); gl_SecondaryFragColorEXT = vec4(1.0); }
