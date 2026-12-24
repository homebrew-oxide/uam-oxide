#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 color;
void main() {
    vec4 r = a;
    for (float f = 0.0; f < 2.0; f += 0.5) r.x += f;
    for (double d = 3.0lf; d >= 1.0lf; d -= 1.0lf) r.y += float(d);
    for (uint u = 6u; u > 0u; u -= 2u) r.z += float(u);
    for (int i = 4; 0 < i; i--) r.w += float(i);
    for (int i = 0; 3 != i; ++i) r.x *= a.y;
    for (int i = 0; !(i >= 3); i++) r.y *= a.z;
    for (int i = 1; i < 100; i *= 2) r.z += 1.0;
    for (int i = 0; i == 0; i++) r.z += 2.0;
    int k = 0;
    do { r.x += float(k); k++; } while (k < 3);
    k = 5;
    while (k-- > 0) r.y += 0.5;
    // Two ways out, the first with a known count, and one in the other branch.
    for (int i = 0; i < 4; i++) { if (r.x > 50.0) break; r.x += a.x; }
    for (int i = 0; ; i++) { r.y += a.y; if (i < 3) { r.z += 1.0; } else { r.w += 1.0; break; } }
    for (int i = 0; ; i++) { if (i >= 2) { r.x += 5.0; break; } r.x += a.w; if (r.x > 9.0) { r.y += 3.0; break; } r.w -= 1.0; }
    for (int i = 0; i < 3; i++) { if (i == 5) break; r.z -= a.z; }
    // Loops that run never or once.
    for (int i = 3; i < 3; i++) r = vec4(0.0);
    while (true) { r.x += 0.125; break; }
    for (int i = 0; i < 1; i++) { r.y += 0.125; }
    for (int i = 0; i < 2; i++) for (int j = 0; j < 2; j++) r.z += float(i * j) * a.x;
    for (int i = 0; i < 2; i++) for (int j = 0; j < n.x; j++) r.w += float(i + j) * a.x;
    // The count is not known, or it is too large.
    for (int i = 0; i < n.y; i++) r.x += 1.0;
    for (int i = n.z; i < 4; i++) r.y += 1.0;
    for (int i = 0; i < 1000; i++) r.z = r.z * a.x + r.y;
    for (int i = 0; i < 8; i += n.w) r.w += 1.0;
    for (int i = 0; i < 4; i++) { if (r.x > 3.0) i++; r.w += float(i); }
    float list[4] = float[4](a.x, a.y, a.z, a.w);
    for (int i = 0; i < 4; i++) r.x += list[i] * list[3 - i];
    for (int i = 0, j = 4; i < j; i++, j--) r.y += float(i - j);
    int late = 0, outer = 0;
    if (r.x > 1.0) r.x = 1.0;
    for (; late < 3; late++) r.y += a.x;
    for (int i = 0; i < 2; i++) for (; outer < 3; outer++) r.z += a.x;
    color = r;
}
