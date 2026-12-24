#version 460
layout(location = 0) out vec4 color;
subroutine float kind(float x);
subroutine uniform kind chosen;
subroutine uniform kind chosen2;
subroutine(kind) float one(float x) { return x; }
void main() { bool same = chosen == chosen2; color = vec4(same); }
