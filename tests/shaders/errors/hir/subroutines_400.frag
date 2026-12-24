//: 0:12(24): error: function declaration `declared' cannot have subroutine prepended
//: 0:13(42): error: function `indexed' return type has qualifiers
//: 0:13(42): error: subroutine index requires GL_ARB_explicit_uniform_location or GLSL 4.30
//: 0:16(6): error: function `made' return type can't be a subroutine type
//: 0:16(22): error: subroutine name cannot be a constructor `kind'
//: 0:16(15): error: `return' with wrong type error, in function `made' returning kind
//: 0:18(42): error: subroutine name cannot be a constructor `kind'
//: 0:18(28): error: operands to arithmetic operators must be numeric
//: 0:18(23): error: cannot construct `vec4' from a non-numeric data type
#version 400
subroutine float kind(float x);
subroutine(kind) float declared(float x);
subroutine(kind) layout(index = 1) float indexed(float x) { return x; }
subroutine(kind) float same(float x) { return x; }
subroutine uniform kind chosen;
kind made() { return kind(1.0); }
out vec4 color;
void main() { color = vec4(chosen(1.0) + kind(1.0)); }
