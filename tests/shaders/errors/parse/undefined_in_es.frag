//: 0:4(6): preprocessor error: undefined macro A in expression (illegal in GLES)
//: 0:5(13): preprocessor error: undefined macro B in expression (illegal in GLES)
#version 320 es
#if A
#elif B == 1
#endif
#if 1 || C
#endif
