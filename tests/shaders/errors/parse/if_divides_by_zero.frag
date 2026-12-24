//: 0:4(10): preprocessor error: division by 0 in preprocessor directive
//: 0:6(10): preprocessor error: zero modulus in preprocessor directive
#version 460
#if 1 / 0
#endif
#if 1 % 0
#endif
