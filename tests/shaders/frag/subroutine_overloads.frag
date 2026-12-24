#version 460
subroutine float one(float x);
subroutine float two(float x, out float y);
layout(location = 0) in vec4 a;
layout(location = 1) flat in int n;
layout(location = 0) out vec4 color;
layout(index = 2) subroutine(one) float twice(float x) { return x * 2.0; }
layout(index = 5) subroutine(one) float half_of(float x) { return x * 0.5; }
subroutine(two) float both(float x, out float y) { y = x + 1.0; return x - 1.0; }
subroutine(two) float other(float x, out float y) { y = -x; return x * x; }
layout(location = 0) subroutine uniform one first;
layout(location = 1) subroutine uniform two second;
layout(location = 2) subroutine uniform one list[2];
void main() {
    float y;
    color.x = first(a.x);
    color.y = second(a.y, y);
    color.z = y + list[n](a.z);
    color.w = list[1](first(a.w));
}
