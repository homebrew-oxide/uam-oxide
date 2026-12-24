//: 0:34(10): error: could not implicitly convert operands to arithmetic operator
//: 0:35(10): error: could not implicitly convert operands to modulus (%) operator
//: 0:36(12): error: LHS of operator % must be an integer
//: 0:37(10): error: RHS of operator % must be an integer
//: 0:38(11): error: could not implicitly convert operands to relational operator
//: 0:39(11): error: operands to relational operators must be scalar and numeric
//: 0:40(10): error: could not implicitly convert operands to `&` operator
//: 0:40(10): error: type mismatch
//: 0:41(10): error: RHS of `|' must be an integer
//: 0:41(10): error: type mismatch
//: 0:42(10): error: LHS of `^' must be an integer
//: 0:42(10): error: type mismatch
//: 0:43(11): error: operands of `==' must have the same type
//: 0:44(12): error: type mismatch
//: 0:45(12): error: operands of `&' cannot be vectors of different sizes
//: 0:45(12): error: type mismatch
//: 0:46(10): error: operand of `~' must be an integer
//: 0:47(10): error: RHS of operator << must be an integer or integer vector
//: 0:47(10): error: type mismatch
//: 0:48(10): error: LHS of operator >> must be an integer or integer vector
//: 0:48(10): error: type mismatch
//: 0:49(10): error: if the first operand of << is scalar, the second must be scalar as well
//: 0:49(10): error: type mismatch
//: 0:50(12): error: vector operands to operator << must have same number of elements
//: 0:50(12): error: type mismatch
//: 0:51(2): error: could not implicitly convert operands to arithmetic operator
//: 0:51(2): error: could not implicitly convert error to int
#version 330
in vec4 v;
out vec4 color;
uniform int i;
uniform uint u;
void main() {
    int a = i + u;
    int b = i % u;
    float c = v.x % 2;
    int d = i % v.x;
    bool e = i < u;
    bool f = v < v;
    int g = i & u;
    int h = i | v.x;
    int j = v.x ^ i;
    bool k = i == u;
    ivec3 l = ivec2(1) % ivec3(1);
    ivec2 m = ivec2(1) & ivec3(1);
    int n = ~v.x;
    int o = i << v.x;
    int p = v.x >> i;
    int q = i << ivec2(1);
    ivec2 r = ivec2(1) << ivec3(1);
    i += u;
    color = v;
}
