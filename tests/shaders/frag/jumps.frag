#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 color;

float both_return(float x) { if (x > 0.5) { x *= 2.0; return x; } else { x += 1.0; return x; } }
float early(float x) {
    if (x < 0.0) return 0.0;
    if (x > 9.0) { x -= 9.0; if (x > 5.0) return 5.0; x *= 0.5; }
    x += 1.0;
    return x * x;
}
float in_loop(float x) {
    for (int i = 0; i < n.x; i++) {
        x += a.y;
        if (x > 10.0) return x;
        for (int j = 0; j < n.y; j++) {
            if (x > 8.0) return -x;
            x *= 1.5;
            if (j == n.z) break;
        }
    }
    return x + 1.0;
}
void nothing(inout float x) { if (x > 1.0) { x = 1.0; return; } x += 0.5; return; }
int last_in_switch(int i) { switch (i) { case 0: return 4; case 1: i += 2; case 2: return i; default: break; } return 9; }

void main() {
    vec4 r = vec4(both_return(a.x), early(a.y), in_loop(a.z), a.w);
    nothing(r.w);
    int i = 0;
    while (true) {
        i++;
        if (i > n.x) { r.x += 1.0; break; } else { r.y += 1.0; continue; }
    }
    do {
        i--;
        if (r.x > 3.0) { r.x -= 1.0; continue; } else { r.x += 0.25; continue; }
    } while (i > n.w);
    for (;;) {
        if (r.z > a.x) { r.z *= 0.5; break; } else { r.z += 2.0; break; }
    }
    for (int k = 0; k < n.y; k++) {
        if (k == 3) continue;
        r.w += float(k);
        if (r.w > 30.0) { r.w = 0.0; break; }
        if (k == 7) { r.w += 1.0; continue; }
        r.w *= 1.1;
        continue;
    }
    color = r + float(last_in_switch(n.x));
    if (r.x > 100.0) return;
    color.x += 1.0;
    if (r.y > 100.0) { color.y = 0.0; return; } else { color.z = 1.0; return; }
}
