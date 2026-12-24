#version 460
subroutine vec4 pick(vec4 v);
#define ONE(n) subroutine(pick) vec4 f##n(vec4 v) { return v; }
#define FOUR(n) ONE(n##0) ONE(n##1) ONE(n##2) ONE(n##3)
#define SIXTEEN(n) FOUR(n##0) FOUR(n##1) FOUR(n##2) FOUR(n##3)
#define ALL(n) SIXTEEN(n##0) SIXTEEN(n##1) SIXTEEN(n##2) SIXTEEN(n##3)
ALL(0) ALL(1) ALL(2) ALL(3)
ONE(4)
subroutine uniform pick choose;
layout(location = 0) out vec4 color;
void main() { color = choose(vec4(1.0)); }
