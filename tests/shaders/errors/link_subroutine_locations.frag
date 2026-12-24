#version 460
layout(location = 0) out vec4 color;
subroutine float kind(float x);
layout(location = 0) subroutine uniform kind a;
layout(location = 0) subroutine uniform kind b;
subroutine(kind) float one(float x) { return x; }
void main() { color = vec4(a(1.0) + b(1.0)); }
