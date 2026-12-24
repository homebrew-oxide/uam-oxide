#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) flat in int number;
layout(location = 0) out vec4 color;

bool both(bool x, bool y) { return x && y; }
bool any_of(bool x, bool y) { return x || y; }
bool one_of(bool x, bool y) { return x ^^ y; }

vec4 select(vec4 x, vec4 y, bvec4 second) { return mix(x, y, second); }

void main() {
    bool p = a.x > b.x, q = a.y > b.y, r = number == 3;
    vec4 sum = vec4(0.0);
    sum.x += float(both(true, p)) + float(both(q, true)) + float(both(false, r)) + float(both(p, p));
    sum.x += float(both(!p, !q)) + float(!both(p, r));
    sum.y += float(any_of(false, p)) + float(any_of(q, false)) + float(any_of(true, r)) + float(any_of(p, p));
    sum.y += float(any_of(!r, !q)) + float(!any_of(p, r));
    sum.z += float(one_of(false, p)) + float(one_of(q, false)) + float(one_of(true, r)) + float(one_of(p, true));
    sum.z += float(one_of(p, p)) + float(one_of(p, q));
    sum.w += float(!(a.x != b.x)) + float(!(a == b)) + float(!(a != b)) + float(!!q) + float(!(number < 4));
    sum.w += float(!all(equal(a.xy, b.xy))) + float(!any(notEqual(a.zw, b.zw)));
    if (both(p, true) && !any_of(q, r))
        sum *= 2.0;
    // Two conditions that become one.
    if (a.z > 0.5) {
        if (b.z > 0.5) {
            sum += b;
        }
    }
    if (a.w > 0.5) {
        if (b.w > 0.5) { sum += b; } else { sum -= b; }
    }
    if (a.w > 0.75) {
    } else {
        float unused = a.x;
        if (b.w > 0.75) discard;
    }
    bool never = false, always = true;
    if (never) discard;
    sum += select(a, b, bvec4(false)) + select(b, a, bvec4(true)) + select(a, b, bvec4(p, q, r, never));
    if (p && r)
        if (always) discard;
    sum += clamp(float(p) + float(q), 0.0, 1.0) + float(p) * float(r);
    color = sum;
}
