//: 0:5(1): error: xfb_buffer layout qualifier is invalid (-1 < 0)
//: 0:6(1): error: xfb_buffer must be an integral constant expression
//: 0:7(9): error: syntax error, unexpected ';'
#version 460
layout(xfb_buffer = -1, xfb_stride = 4) out vec4 a;
layout(xfb_buffer = 1.5, xfb_stride = 4) out vec4 b;
int c = ;
