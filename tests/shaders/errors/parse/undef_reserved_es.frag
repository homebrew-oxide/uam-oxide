//: 0:4(1): preprocessor error: Built-in (pre-defined) names cannot be undefined.
//: 0:5(1): preprocessor warning:  names containing consecutive underscores are reserved.
#version 320 es
#undef __LINE__
#undef A__B
