#version 460
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 v;
void main() {
    gl_Position = a;
    for (int i = 0; i < int(a.x); i++) {
        if (i == 7) continue;
        v += a * float(i);
        if (v.x > 3.0) { v.y = 2.0; return; }
        do { v.z += 1.0; if (v.z > a.y) break; } while (v.w < 3.0);
        switch (i & 3) { case 0: v.x += 1.0; case 1: v.y += 1.0; break; case 2: continue; default: v *= 2.0; }
    }
    v.w = 1.0;
}
