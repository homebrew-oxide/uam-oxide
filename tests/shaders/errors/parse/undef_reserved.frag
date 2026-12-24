//: 0:6(1): preprocessor error: Built-in (pre-defined) names beginning with GL_ cannot be undefined.
//: 0:7(1): preprocessor warning:  names containing consecutive underscores are reserved.
//: 0:8(1): preprocessor warning:  names containing consecutive underscores are reserved.
//: 0:9(10): preprocessor error: syntax error, unexpected IDENTIFIER, expecting NEWLINE
#version 460
#undef GL_ES
#undef __LINE__
#undef A__B
#undef A B
