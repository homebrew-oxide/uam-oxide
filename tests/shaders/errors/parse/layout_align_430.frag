//: 0:4(8): error: align qualifier requires GLSL 4.40 or ARB_enhanced_layouts
//: 0:4(8): error: unrecognized layout identifier `align'
#version 430
layout(align = 16) uniform A { int a; };
