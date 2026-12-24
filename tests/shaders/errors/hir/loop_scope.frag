//: 0:9(2): error: invalid type `A' in declaration of `a'
//: 0:11(2): error: invalid type `B' in declaration of `b'
//: 0:15(2): error: invalid type `D' in declaration of `f'
//: 0:17(2): error: invalid type `E' in declaration of `g'
#version 460
layout(location = 0) out vec4 color;
void main() {
    if (true) struct A { float x; };
    A a;
    while (true) struct B { float x; };
    B b;
    do struct C { float x; }; while (false);
    C c;
    for (struct D { float x; } d; ; ) { D e; }
    D f;
    for (;;) struct E { float x; };
    E g;
    { struct F { float x; }; }
    struct F { float x; };
    F h;
    color = vec4(1.0);
}
