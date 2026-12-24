//: 0:10(9): preprocessor error: Redefinition of macro A
//:
//: 0:13(9): preprocessor error: Redefinition of macro F
//:
//: 0:14(9): preprocessor error: Redefinition of macro A
//:
#version 460
#define A 1
#define A  1
#define A 2
#define F(x) x
#define F(x) x
#define F(y) y
#define A(x) 1
