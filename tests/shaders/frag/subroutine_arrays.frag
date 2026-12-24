#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 v;
layout(binding = 0) uniform U { int i; };
subroutine vec4 effect(vec4 x, float y);
subroutine uniform effect effects[3];
subroutine uniform effect nested[2][2];
layout(location = 9) subroutine uniform effect single;
subroutine(effect) vec4 add(vec4 x, float y) { return x + y; }
subroutine(effect) vec4 scale(vec4 x, float y) { return x * y; }
layout(index = 5) subroutine(effect) vec4 swizzle(vec4 x, float y) { return y > 0.5 ? x.wzyx : x; }
void main() { color = effects[i](v, 1.0) + effects[2](v, v.x) + nested[1][i](v, 2.0) + single(v, 0.2); }
