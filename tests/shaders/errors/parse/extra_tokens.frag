//: 0:4(10): preprocessor error: extra tokens at end of directive
//: 0:6(11): preprocessor error: extra tokens at end of directive
#version 460
#ifdef A B
#endif
#ifndef A B
#endif
