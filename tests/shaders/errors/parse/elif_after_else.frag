//: 0:6(1): preprocessor error: #elif after #else
//: 0:10(1): preprocessor error: #elif after #else
#version 460
#if 1
#else
#elif 1
#endif
#if 0
#else
#elif
#endif
