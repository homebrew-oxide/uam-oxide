#version 460
layout(location = 0) in vec4 c;
layout(location = 1) flat in int n;
layout(location = 0) out vec4 o;
float classify(int k) {
    switch (k) {
    case 0: return 1.0;
    case 1:
    case 2: { float x = c.x; if (x > 0.5) break; return x; }
    case 3: k++;
    default: return float(k);
    case 9: break;
    }
    return -1.0;
}
void main() {
    float s = 0.0;
    int i = 0;
    while (i < n) { if (i == 7) { i += 2; continue; } s += c[i & 3]; if (s > 100.0) break; i++; }
    do { s *= 0.5; } while (s > 1.0);
    for (;;) { s += 1.0; if (s > c.w) break; }
    for (int a = 0; a < n; a++) for (int b = a; b < n; b++) { if (b == a * 2) continue; if (b > 20) return; s += float(a ^ b); }
    bool t = c.x > 0.0 && c.y > 0.0 || c.z < 0.0 ^^ c.w == 1.0;
    o = vec4(s, classify(n), t ? 1.0 : 0.0, !t && any(lessThan(c, vec4(0))) ? s : c.x);
}
