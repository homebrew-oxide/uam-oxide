#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 color;

float search(float x) {
    for (int i = 0; i < n.x; i++) {
        x += a.x;
        for (int j = 0; j < 9; j++) {
            x += a.y;
            if (x > 4.0)
                return x;
        }
        return x + 1.0;
    }
    return x;
}

void main() {
    vec4 r = a;
    // The later exit is never used.
    for (int i = 0; i < 6; i++) { if (i > 3) { r.x += 9.0; break; } r.x += a.y; }
    for (int i = 0; i < 3; i++) { if (i > 3) { r.x += 9.0; break; } r.x += a.y; }
    for (int i = 0; i < 3; i++) { if (i <= 3) { r.y += a.x; } else { r.y += 9.0; break; } r.x += a.y; }
    for (int i = 0; i < 9; i++) { if (i >= 2) break; if (i >= 4) break; if (i < 5) r.z += 1.0; else break; r.w -= a.z; }
    // The last instruction leaves the loop.
    for (int i = 0; i < 3; i++) { r.x += a.z; break; }
    for (int i = 0; i < 3; i++) { r.x += a.z; if (r.x > 5.0) r.y = 1.0; else r.z = 1.0; break; }
    while (true) { if (r.x > 7.0) break; r.y += 0.5; break; }
    for (int i = 0; i < 3; i++) { if (r.y > 5.0) { r.y -= 1.0; break; } r.x += 1.0; if (r.x > 9.0) break; r.y += 1.0; }
    for (int i = 0; i < 0; i++) r.x += 1.0;
    for (int i = 0; ; i++) { r.w += a.w; if (i >= 2) { r.w += 1.0; break; } r.z *= a.w; if (r.z < 0.1) break; }
    for (int i = 0; ; i++) { if (r.z > 0.1) { r.z -= 0.25; } else { r.x += 1.0; break; } if (i < 3) { r.y += 0.5; } else { r.w += 0.5; break; } }
    for (int i = 0; i < 3; ) { r.x *= 1.5; }
    for (int i = 0; i < 20000; i++) { r.y = r.y * a.y + 1.0; }
    while (true) { break; }
    int k = 0;
    while (true) { if (k >= 3) break; k++; r.x += a.w; if (r.x > 3.0) r.y += 1.0; break; }
    color = r + search(a.w);
}
