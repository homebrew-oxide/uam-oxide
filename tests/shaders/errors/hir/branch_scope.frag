//: 0:23(2): error: invalid type `A' in empty declaration
//: 0:24(2): error: invalid type `A' in declaration of `a'
//: 0:25(2): error: invalid type `A' in declaration of `b'
//: 0:26(4): error: declaration of function `make' not allowed within function body
//: 0:26(4): error: function `make' has undeclared return type `A'
//: 0:27(7): error: declaration of function `take' not allowed within function body
//: 0:27(12): error: invalid type `A' in declaration of `x'
//: 0:28(7): error: declaration of function `take_unnamed' not allowed within function body
//: 0:28(20): error: invalid type `A' in declaration of `(null)'
//: 0:29(2): error: `a' undeclared
//: 0:29(2): error: type mismatch
//: 0:29(2): error: value of type float cannot be assigned to variable of type error
//: 0:30(2): error: unknown type `A' (structure name may be shadowed by a variable with the same name)
//: 0:31(12): error: unknown type `A' (structure name may be shadowed by a variable with the same name)
//: 0:31(12): error: type mismatch
//: 0:32(17): error: default precision statements apply only to float, int, and opaque types
//: 0:34(2): error: invalid type `A' in declaration of `d'
//: 0:35(2): error: invalid type `A' in declaration of `e'
#version 460
layout(location = 0) out vec4 color;
void main() {
    if (true) struct A { float x; };
    A;
    A a;
    A b[2];
    A make();
    void take(A x);
    void take_unnamed(A);
    a.x = 1.0;
    A(1.0);
    color.x = A(1.0).x;
    precision lowp A;
    precision lowp float;
    const A d = A(1.0);
    A e = { 1.0 };
}
