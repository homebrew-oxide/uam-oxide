#version 460
layout(location = 0) out vec4 color;
subroutine float kind(float x);
subroutine float empty(float x);
subroutine uniform kind chosen;
subroutine uniform empty never;
subroutine(kind) float one(float x) { return x; }
void main() { color = vec4(chosen(1.0) + never(1.0)); }
