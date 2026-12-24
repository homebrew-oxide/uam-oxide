//: 0:5(9): preprocessor error: Error: macro F invoked with 2 arguments (expected 1)
//:
#version 460
#define F(x) x
int a = F(1, 2);
