#version 460
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
struct Pair { float a; vec4 b[2]; };
void main() {
    float a, b, c;
    a = b = c = v.x;
    a += b -= c *= 2.0;
    vec4 d = v;
    d.xy = d.yx = vec2(a, b);
    d.wzyx.xy += 1.0;
    d.x++, --d.y;
    d.zw++;
    Pair p, q;
    p.b[0] = v;
    p.b[1] = p.b[0].wzyx;
    p.a = 1.0;
    q = p;
    bool same = p == q, differs = p.b != q.b;
    int i = 0;
    p.b[i++].x = float(i);
    p.b[i--][i] += 2.0;
    while (i++ < 3) if (same) continue; else break;
    do { a += 1.0; if (a > 4.0) break; } while (i-- > 0);
    for (;;) { if (differs) break; discard; }
    color = d + p.b[1] + vec4(a = b, c, 0.0, 1.0);
}
