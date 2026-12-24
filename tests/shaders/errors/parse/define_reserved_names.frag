//: 0:7(9): preprocessor warning: Macro names containing "__" are reserved for use by the implementation.
//:
//: 0:8(9): preprocessor error: Macro names starting with "GL_" are reserved.
//:
//: 0:9(9): preprocessor error: "defined" cannot be used as a macro name
#version 460
#define A__B 1
#define GL_foo 1
#define defined 1
