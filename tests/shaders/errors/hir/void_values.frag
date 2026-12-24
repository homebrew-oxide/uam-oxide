//: 0:31(13): error: array size must be integer type
//: 0:33(10): error: array size must be integer type
//: 0:34(2): error: value of type void cannot be assigned to variable of type vec4
//: 0:35(11): error: `==':  wrong operand types: no operation `==' exists that takes a left-hand operand of type 'void' or a right operand of type 'void'
//: 0:36(11): error: `==':  wrong operand types: no operation `==' exists that takes a left-hand operand of type 'void' or a right operand of type 'void'
//: 0:37(11): error: `!=':  wrong operand types: no operation `!=' exists that takes a left-hand operand of type 'void' or a right operand of type 'void'
//: 0:38(12): error: operands to arithmetic operators must be numeric
//: 0:39(6): error: if-statement condition must be scalar boolean
//: 0:40(2): error: operands to arithmetic operators must be numeric
//: 0:41(3): error: operand of `!' must be scalar boolean
//: 0:42(2): error: operands to arithmetic operators must be numeric
//: 0:45(10): error: cannot construct `vec4' from a non-numeric data type
//: 0:46(8): error: array index must be integer type
//: 0:47(12): error: cannot dereference non-array / non-matrix / non-vector
//: 0:48(2): error: cannot access field `x' of non-structure / non-vector
//: 0:48(2): error: type mismatch
//: 0:49(15): error: type error in array constructor: expected: float, found void
//: 0:50(14): error: aggregates can only initialize vectors, matrices, arrays, and structs
//: 0:51(2): error: initializer of type void cannot be assigned to variable of type float
//: 0:52(12): error: no matching function for call to `sin(void)'; candidates are:
//: 0:52(12): error:    float sin(float)
//: 0:52(12): error:    vec2 sin(vec2)
//: 0:52(12): error:    vec3 sin(vec3)
//: 0:52(12): error:    vec4 sin(vec4)
//: 0:53(10): error: switch-statement expression must be scalar integer
//: 0:54(20): error: switch statement case label must be a constant expression
//: 0:55(9): error: loop condition must be scalar boolean
#version 460
layout(location = 0) out vec4 color;
void nothing() {}
float sized[nothing()];
void main() {
    float a[nothing()];
    color = nothing();
    bool b = nothing() == 1;
    bool c = nothing() == nothing();
    bool d = nothing() != nothing();
    float e = nothing() + 1.0;
    if (nothing()) { }
    nothing()++;
    !nothing();
    -nothing();
    true ? nothing() : nothing();
    nothing(), color = vec4(1.0);
    color = vec4(nothing());
    color[nothing()] = 1.0;
    nothing()[0];
    nothing().x;
    float f[2] = float[2](nothing(), 1.0);
    float g = { nothing() };
    float h = nothing();
    float i = sin(nothing());
    switch (nothing()) { case 1: break; }
    switch (1) { case nothing(): break; }
    while (nothing()) { break; }
}
