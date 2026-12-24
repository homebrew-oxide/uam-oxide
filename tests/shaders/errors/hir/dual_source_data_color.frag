//: 0:5(1): error: identifier `gl_SecondaryFragColorEXT' uses reserved `gl_' prefix
//: 0:0(0): error: fragment shader writes to both `gl_FragData' and `gl_FragSecondaryColorEXT'
//: 0:0(0): error: Dual source blending requires EXT_blend_func_extended
#version 130
vec4 gl_SecondaryFragColorEXT;
void main() { gl_FragData[0] = vec4(1.0); gl_SecondaryFragColorEXT = vec4(1.0); }
