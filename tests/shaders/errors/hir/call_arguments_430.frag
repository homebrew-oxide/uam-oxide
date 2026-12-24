//: 0:26(35): error: parameter `interpolant` must not be swizzled
//: 0:26(10): error: cannot construct `vec4' from a non-numeric data type
//: 0:27(6): warning: `a' used uninitialized
//: 0:27(6): error: function parameter 'out x' is not an lvalue
//: 0:28(7): warning: `a' used uninitialized
//: 0:28(7): error: function parameter 'inout x' is not an lvalue
//: 0:29(7): warning: `a' used uninitialized
//: 0:29(6): error: function parameter 'out x' is not an lvalue
//: 0:30(6): error: function parameter 'out x' is not an lvalue
//: 0:31(6): warning: `a' used uninitialized
//: 0:31(6): error: function parameter 'out x' references a post-increment operation
//: 0:32(6): error: function parameter 'out x' references a pre-decrement operation
//: 0:34(7): warning: left-hand operand of comma expression has no effect
//: 0:36(6): error: function parameter 'out x' is not an lvalue
//: 0:37(6): error: function parameter 'out x' references the read-only variable 'v'
//: 0:40(2): error: non-lvalue in assignment
//: 0:41(22): error: parameter `interpolant` must be a shader input
#version 430
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
void set(out float x) { x = 1.0; }
void both(inout float x) { x += 1.0; }
const float fixed_value = 1.0;
void main() {
    float a;
    color = vec4(interpolateAtOffset(v.x, vec2(0.0)));
    set(a + 1.0);
    both(a * 2.0);
    set(-a);
    set(1.0);
    set(a++);
    set(--a);
    both(a = 1.0);
    set((a, a));
    set(v.x > 0.0 ? a : a);
    set(fixed_value);
    set(v.x);
    set(float(a));
    vec2 p;
    p.xx = vec2(1.0);
    interpolateAtOffset(p, vec2(0.0));
}
