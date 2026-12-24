#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) flat in ivec4 i;
layout(location = 3) flat in uvec4 u;
layout(location = 4) flat in dvec2 d;
void main() {
    vec4 r = min(min(a, vec4(1.0, 2.0, 3.0, 4.0)), vec4(4.0, 3.0, 2.0, 1.0));
    r += max(vec4(0.5), max(vec4(0.1, 0.9, 0.5, 0.2), a)) + min(max(a, 0.25), 0.75) + max(min(a, vec4(0.1, 0.2, 0.3, 0.4)), 0.35);
    r += min(max(a, b), min(b, 0.5)) + max(max(min(a, 2.0), 1.0), min(b, 1.5)) + min(a.x, min(b.x, min(a.y, 0.5))) + clamp(clamp(a, 0.0, 1.0), 0.25, 2.0);
    ivec4 j = min(max(i, 3), ivec4(7, 2, 9, 4)) + max(min(i, 8), min(i, -2)) + clamp(i, -5, 5);
    uvec4 w = min(max(u, 3u), 7u) + max(min(u, uvec4(1u, 2u, 3u, 4u)), 2u);
    dvec2 e = min(max(d, 0.5lf), dvec2(0.25lf, 1.5lf));
    color = r + vec4(j) + vec4(w) + vec4(e, e) + (a.x < 1.0 && a.x > 1.0 ? b : a);
}
