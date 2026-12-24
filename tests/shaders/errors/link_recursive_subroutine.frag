#version 460
subroutine float step_type(float v);
subroutine uniform step_type next;
subroutine(step_type) float again(float v) { return next(v) + 1.0; }
layout(location = 0) out vec4 color;
void main() { color = vec4(next(1.0)); }
