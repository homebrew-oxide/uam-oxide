#version 460
layout(location = 0) out vec4 color;
subroutine float kind(float x);
subroutine uniform kind chosen;
subroutine(kind) float one(float x) { return x; }
float one(vec2 x) { return x.x; }
void main() { color = vec4(chosen(1.0) + one(vec2(1.0))); }
