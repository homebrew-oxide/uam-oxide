//: 0:7(18): error: identifier `gl_FragCoord' uses reserved `gl_' prefix
//: 0:9(14): error: function `made' return type can't be a subroutine type
//: 0:11(1): warning: empty declaration
//: 0:13(34): error: subroutine name cannot be a constructor `gl_FragCoord'
#version 460
layout(location = 0) out vec4 color;
subroutine float gl_FragCoord(float x);
subroutine uniform gl_FragCoord other;
gl_FragCoord made();
void use(gl_FragCoord x);
gl_FragCoord;
gl_FragCoord variable;
void main() { color = vec4(1.0); gl_FragCoord(1.0); }
