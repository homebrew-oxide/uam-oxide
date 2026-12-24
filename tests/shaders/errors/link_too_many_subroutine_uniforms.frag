#version 460
subroutine vec4 pick(vec4 v);
subroutine(pick) vec4 one(vec4 v) { return v; }
layout(location = 1000) subroutine uniform pick choose[25];
layout(location = 0) out vec4 color;
layout(location = 0) flat in int i;
void main() { color = choose[i](vec4(1.0)); }
