//: 0:4(17): error: explicit stream requires GL_ARB_gpu_shader5 extension or GLSL 4.00
//: 0:4(8): error: unrecognized layout identifier `stream'
#version 330
layout(stream = 1) out;
