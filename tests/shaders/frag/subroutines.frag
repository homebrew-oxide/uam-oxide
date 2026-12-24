#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color;
subroutine vec4 Shade(vec4 x);
subroutine(Shade) vec4 plain(vec4 x) { return x; }
subroutine(Shade) vec4 twice(vec4 x) { return x * 2.0; }
subroutine(Shade) vec4 swapped(vec4 x) { return x.wzyx; }
layout(location = 0) subroutine uniform Shade shade;
layout(location = 1) subroutine uniform Shade more[2];
void main() { color = shade(a) + more[1](a) + more[int(a.x)](a); }
