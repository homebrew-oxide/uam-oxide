#version 460
layout(location = 0) in vec4 a;
layout(location = 1) flat in ivec4 i;
layout(location = 0) out vec4 color;
void main() {
    vec4 r = a, q = a.wzyx;
    float list[3] = float[3](a.x, a.y, a.z);
    // Branches that are deeper than 16 become assignments with conditions.
    if (i.x > 0) { r.x += 1.0;
    if (i.y > 0) { r.y += 1.0;
    if (i.z > 0) { r.z += 1.0;
    if (i.w > 0) { r.w += 1.0;
    if (i.x > 1) { r.x *= 2.0;
    if (i.y > 1) { r.y *= 2.0;
    if (i.z > 1) { r.z *= 2.0;
    if (i.w > 1) { r.w *= 2.0;
    if (i.x > 2) { r.x -= 3.0;
    if (i.y > 2) { r.y -= 3.0;
    if (i.z > 2) { r.z -= 3.0;
    if (i.w > 2) { r.w -= 3.0;
    if (i.x > 3) { r.x *= r.y;
    if (i.y > 3) { r.y *= r.z;
    if (i.z > 3) { r.z *= r.w;
    if (i.w > 3) { r.w *= r.x;
        if (i.x > 4) {
            r.xy = r.yx;
            q[i.x & 3] = 5.0;
            if (i.y > 4) { r.x = 7.0; list[1] = q.x; } else { r.y = 8.0; list[i.y] = q.y; }
            if (i.z > 4) { if (i.w > 4) { r.w = a.x; } r.z += r.w; q = r; }
        } else {
            r.zw = r.wz + 1.0;
            r.x += q[i.y & 3];
            if (i.y == 7) list[2] = 0.0; else if (i.y == 8) list[0] = r.x;
        }
        bool found = i.z == 9;
        if (found) { r += q; found = i.w == 9; if (found) q += r; }
        // These stay branches.
        if (i.w > 5) { r.x = 3.0; discard; }
        if (i.w > 6) { for (int k = 0; k < i.y; k++) r.x += r.y; }
    } else { r.x = 0.5; }
    } } } } } } } } } } } } } } }
    color = r + q + list[0] + list[1] * list[2];
}
