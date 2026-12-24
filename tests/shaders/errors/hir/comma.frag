//: 0:12(7): warning: left-hand operand of comma expression has no effect
//: 0:14(25): warning: left-hand operand of comma expression has no effect
//: 0:15(2): warning: left-hand operand of comma expression has no effect
//: 0:15(5): warning: left-hand operand of comma expression has no effect
//: 0:16(2): warning: left-hand operand of comma expression has no effect
//: 0:16(13): error: length method takes no arguments
#version 460
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
void main() {
    float a = 1.0, b;
    b = (a, 2.0);
    b = (a = 3.0, 2.0);
    for (int i = 0; i < 3; i, i++) color = v;
    a, b, color = v;
    vec4(1.0), color.length(vec4(1.0));
}
