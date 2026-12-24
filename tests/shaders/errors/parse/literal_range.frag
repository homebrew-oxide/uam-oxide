//: 0:6(9): error: literal value `4294967296' out of range
//: 0:7(9): warning: signed literal value `2147483649' is interpreted as -2147483647
//: 0:9(10): error: literal value `0x1ffffffffu' out of range
//: 0:10(9): error: syntax error, unexpected ';'
#version 460
int a = 4294967296;
int b = 2147483649;
int c = 2147483648;
uint d = 0x1ffffffffu;
int e = ;
