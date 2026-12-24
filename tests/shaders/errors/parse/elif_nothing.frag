//: 0:5(1): preprocessor error: #elif with no expression
//: 0:8(1): preprocessor warning: ignoring illegal #elif without expression
#version 460
#if 0
#elif
#endif
#if 1
#elif
#endif
