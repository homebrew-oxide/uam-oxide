#version 460
layout(location = 0) out vec4 color;
subroutine float kind(float x);
subroutine uniform kind chosen;
layout(index = 1) subroutine(kind) float one(float x) { return x; }
layout(index = 1) subroutine(kind) float two(float x) { return x; }
void main() { color = vec4(chosen(1.0)); }
