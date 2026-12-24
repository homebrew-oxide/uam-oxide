//: 0:12(8): warning: GL_ARB_fragment_coord_conventions layout identifier `origin_upper_left' used
//: 0:13(8): warning: GL_AMD_conservative_depth layout qualifier `depth_less' is used
//: 0:13(8): warning: GL_ARB_conservative_depth layout qualifier `depth_less' is used
//: 0:14(8): warning: #version 140 / GL_ARB_uniform_buffer_object layout qualifier `std140' is used
//: 0:14(16): warning: #version 140 / GL_ARB_uniform_buffer_object required for defining uniform blocks
//: 0:15(9): error: syntax error, unexpected ';'
#version 130
#extension GL_ARB_fragment_coord_conventions : warn
#extension GL_ARB_conservative_depth : warn
#extension GL_AMD_conservative_depth : warn
#extension GL_ARB_uniform_buffer_object : warn
layout(origin_upper_left) in vec4 gl_FragCoord;
layout(depth_less) out float gl_FragDepth;
layout(std140) uniform A { int a; };
int b = ;
