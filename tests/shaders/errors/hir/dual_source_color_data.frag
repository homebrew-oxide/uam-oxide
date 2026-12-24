//: 0:5(1): error: identifier `gl_SecondaryFragDataEXT' uses reserved `gl_' prefix
//: 0:0(0): error: fragment shader writes to both `gl_FragColor' and `gl_FragSecondaryDataEXT'
//: 0:0(0): error: Dual source blending requires EXT_blend_func_extended
#version 130
vec4 gl_SecondaryFragDataEXT[1];
void main() { gl_FragColor = vec4(1.0); gl_SecondaryFragDataEXT[0] = vec4(1.0); }
