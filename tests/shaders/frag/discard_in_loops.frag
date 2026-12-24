#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 n;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform sampler2D s;
void drop(float x) { if (x < 0.0) discard; if (x > 9.0) { color = vec4(x); discard; } }
void main() {
    vec4 r = a;
    for (int i = 0; i < n.x; i++) {
        r += texture(s, r.xy);
        if (r.x > 5.0) { r.y = 1.0; discard; }
        if (i == n.y) continue;
        drop(r.z);
        for (int j = 0; j < n.z; j++) { if (r.w > 3.0) discard; r.w *= a.x; if (j > n.w) break; }
        while (r.y > 1.0) { r.y *= 0.5; if (r.z > 2.0) { discard; } else { r.z += 1.0; continue; } }
    }
    color = r;
    if (n.w == 3) discard;
    if (n.w == 4) { discard; } else if (n.w == 5) { color.x = 1.0; } else { discard; }
}
