//: 0:26(2): error: initializer of type float cannot be assigned to variable of type int
//: 0:27(2): error: initializer of type int cannot be assigned to variable of type uint
//: 0:28(2): error: initializer of type int cannot be assigned to variable of type bool
//: 0:29(11): error: size mismatch for matrix multiplication
//: 0:30(11): error: type mismatch
//: 0:31(11): error: size mismatch for matrix multiplication
//: 0:33(2): error: value of type sampler2D cannot be assigned to variable of type vec4
//: 0:34(2): error: image/sampler variables may only be declared as function parameters or uniform-qualified global variables
//: 0:34(2): error: opaque variables must be declared uniform
//: 0:34(16): error: cannot initialize i variable opaque
//: 0:34(2): error: non-lvalue in assignment
//: 0:35(2): error: cannot construct opaque type `sampler2D'
//: 0:36(2): error: assignment to read-only variable 's'
//: 0:37(3): error: operand of `!' must be scalar boolean
//: 0:38(2): error: LHS of `&&' must be scalar boolean
//: 0:39(7): error: RHS of `||' must be scalar boolean
//: 0:40(7): error: RHS of `^^' must be scalar boolean
//: 0:41(2): error: condition of `?:' must be scalar boolean
//: 0:43(6): error: second and third operands of ?: operator must have matching types
//: 0:44(6): error: second and third operands of ?: operator must have matching types
#version 330
uniform sampler2D s;
out vec4 color;
void main() {
    float a = 1;
    int b = 1.0;
    uint c = 1;
    bool d = 1;
    mat2 e = mat2(1.0) * vec3(1.0);
    mat2 f = mat2(1.0) + mat3(1.0);
    vec2 g = vec3(1.0) * mat2(1.0);
    mat2x3 h = mat2x3(1.0) * mat2x3(1.0);
    color = s;
    sampler2D i = s;
    sampler2D(s);
    s = s;
    !a;
    a && d;
    d || b;
    d ^^ a;
    a ? 1 : 2;
    d ? 1 : 2.0;
    d ? 1 : d;
    d ? vec2(1.0) : vec3(1.0);
}
