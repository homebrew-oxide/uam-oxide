#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) flat in ivec4 i;
layout(location = 3) flat in dvec2 d;
layout(location = 5) flat in uvec2 u;
layout(location = 0) out vec4 color;
void main() {
    // Bounds that are smaller in some components and larger in others.
    vec4 sum = min(min(a, vec4(1.0, 5.0, 2.0, 7.0)), vec4(3.0, 2.0, 2.0, 9.0));
    sum += max(max(a, vec4(1.0, 5.0, 2.0, 7.0)), vec4(3.0, 2.0, 2.0, 9.0));
    sum += min(max(a, vec4(0.0, 1.0, 0.0, 1.0)), max(b, vec4(1.0, 0.0, 1.0, 0.0)));
    sum += max(min(a, vec4(0.0, 1.0, 0.0, 1.0)), min(b, vec4(1.0, 0.0, 1.0, 0.0)));
    sum += min(min(a, 3.0), min(b, vec4(2.0, 4.0, 3.0, 1.0))) + max(max(a, 3.0), max(b, vec4(2.0, 4.0, 3.0, 1.0)));
    sum += min(max(min(a, 6.0), 7.0), b) + max(min(max(b, 6.0), 5.0), a) + min(max(a, 2.0), vec4(2.0));
    sum += max(max(max(a, b), vec4(1.0, 5.0, 2.0, 7.0)), vec4(3.0, 2.0, 2.0, 9.0));
    sum += min(min(min(a, b), vec4(1.0, 5.0, 2.0, 7.0)), vec4(3.0, 2.0, 2.0, 9.0));
    sum += min(max(min(max(a, b), vec4(4.0, 5.0, 6.0, 7.0)), vec4(3.0, 2.0, 7.0, 1.0)), vec4(3.5, 6.0, 5.0, 8.0));
    sum += max(min(max(min(a, b), vec4(1.0, 0.0, 2.0, 3.0)), vec4(2.0, 1.0, 1.0, 5.0)), vec4(1.5, 0.5, 3.0, 2.0));
    // A scalar that is used for each component.
    sum += min(vec4(min(a.x, 2.0)), vec4(1.0)) + max(vec4(max(a.y, 2.0)), vec4(3.0)) + min(max(a.zzzz, 5.0), 4.0);
    ivec4 j = min(min(i, ivec4(1, 5, 2, 7)), ivec4(3, 2, 2, 9)) + max(min(i, ivec4(4, 3, 2, 1)), ivec4(1, 2, 3, 4));
    dvec2 e = min(min(d, dvec2(1.0lf, 5.0lf)), dvec2(3.0lf, 2.0lf)) + max(max(d, dvec2(1.0lf, 5.0lf)), dvec2(3.0lf, 2.0lf));
    uvec2 w = max(min(max(u, uvec2(1u, 9u)), uvec2(8u, 3u)), uvec2(4u, 4u));
    color = sum + vec4(j) + vec4(vec2(e), vec2(w));
}
