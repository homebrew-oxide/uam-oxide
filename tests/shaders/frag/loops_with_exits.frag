#version 460
layout(location = 0) in vec4 v;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D t;
float search(float x) {
    for (int i = 0; i < n.x; ++i) {
        if (x > 8.0) return x * 2.0;
        x += texture(t, vec2(x, i)).x;
        for (int j = i; j < n.y; ++j) {
            if (x < 0.0) break;
            if (j == n.z) continue;
            if (x == 3.0) return float(j);
            x -= 0.25;
        }
        if (x == 5.0) discard;
    }
    return x;
}
void main() {
    color = vec4(search(v.x), search(v.y), 0.0, 1.0);
    int i = 0;
    do {
        switch (n[i]) {
        case 0: color.z += 1.0; continue;
        case 1: color.z += 2.0;
        case 2: color.w *= v.z; break;
        default: if (v.w > 0.5) return; color.w += 1.0;
        }
        color.x += color.z;
    } while (++i < 4);
    while (true) {
        color.y *= 0.5;
        if (color.y < 1.0) break;
    }
    for (;;) { if (v.x > v.y) { if (v.z > v.w) return; else break; } color.x += dFdx(v.x); if (color.x > 9.0) discard; }
}
