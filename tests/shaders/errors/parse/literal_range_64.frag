//: 0:5(13): warning: signed literal value `9223372036854775809l' is interpreted as -9223372036854775807
//: 0:8(9): error: syntax error, unexpected ';'
#version 460
#extension GL_ARB_gpu_shader_int64 : enable
int64_t a = 9223372036854775809l;
int64_t b = 9223372036854775808l;
uint64_t c = 99999999999999999999ul;
int d = ;
