#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in int n;
layout(location = 2) flat in uint m;
layout(location = 0) out vec4 o[8];
void set(out vec4 x, vec4 value) { x = value; }
void main() {
    for (int i = 0; i < 8; i++)
        o[i] = a * float(i);
    // More than four elements are found by bisection.
    o[n] = a.wzyx;
    o[m].xz = a.xy;
    o[m + 1u].y = o[n][n & 3];
    if (a.x > 0.5)
        o[n + 1] += o[m];
    set(o[n - 1], a.yyzz);
    vec4 last = o[7 - n];
    o[2] = last;
}
