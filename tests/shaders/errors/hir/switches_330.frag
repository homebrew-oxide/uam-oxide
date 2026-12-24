//: 0:16(20): error: type mismatch with switch init-expression and case label (int != uint)
//: 0:17(20): error: type mismatch with switch init-expression and case label (uint != int)
//: 0:18(10): error: switch-statement expression must be scalar integer
//: 0:19(20): error: switch statement case label must be a constant expression
//: 0:20(20): error: type mismatch with switch init-expression and case label (float != int)
//: 0:21(28): error: duplicate case value
//: 0:21(20): error: this is the previous case label
//: 0:21(47): error: multiple default labels in one switch
//: 0:21(38): error: this is the first default label
#version 330
uniform uint u;
uniform int i;
uniform float f;
out vec4 color;
void main() {
    switch (u) { case 1: color = vec4(1.0); }
    switch (i) { case 1u: color = vec4(1.0); }
    switch (f) { case 1: color = vec4(1.0); }
    switch (i) { case i: color = vec4(1.0); }
    switch (i) { case 1.0: color = vec4(1.0); }
    switch (i) { case 1: case 1: default: default: color = vec4(1.0); }
}
