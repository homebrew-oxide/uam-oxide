#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) in float t;
layout(location = 0) out vec4 color;
layout(location = 1) out vec4 other;

vec4 blend(vec4 x, vec4 y, vec4 s) { return mix(x, y, s); }
vec4 scale(vec4 x, vec4 y, vec4 z) { return fma(x, y, z); }
dvec2 blend(dvec2 x, dvec2 y, dvec2 s) { return mix(x, y, s); }

void main() {
    vec4 zero = vec4(0.0), one = vec4(1.0);
    vec4 sum = blend(a, b, zero) + blend(b, a, one) + blend(a, a, b) + blend(zero, a, b) + blend(a, zero, b);
    sum += scale(zero, a, b) + scale(a, zero, b.yxwz) + scale(a, b, zero) + scale(one, a, b) + scale(a, one, b);
    dvec2 d = dvec2(a.xy);
    sum.xy += vec2(blend(d, dvec2(0.0lf), dvec2(b.xy)));
    // Reciprocals of functions that have an inverse of their own.
    sum += 1.0 / exp2(a) + 1.0 / exp(b) + 1.0 / inversesqrt(a) + 1.0 / sqrt(b) + 1.0 / (1.0 / a);
    sum += exp2(log2(a) * b) + exp2(t * log2(b)) + log(exp(a)) + exp2(log2(a.x)) + exp2(a * b) + pow(a, vec4(2.0)) + pow(b, one);
    // Rounding away from zero that is written by hand.
    vec4 r = sign(a) * floor(abs(a) + 0.5);
    r.x += floor(0.5 + abs(t)) * sign(t) + sign(t) * floor(abs(b.x) + 0.5) + sign(t) * floor(abs(t) + 0.25);
    r.y += sign(t) * floor(abs(t) - 0.5) + sign(t) * floor(t) + sign(t) * floor(t * b.y);
    r.z += a.x * (b.x + -a.y) + a.y + (a.x + -b.y) * t + b.y + (b.x + a.x) * t + a.x + (b.z * a.z) * t + b.z;
    ivec4 whole = ivec4(trunc(a)) + ivec4(uvec4(trunc(b)));
    // Constants that are folded across other operands.
    r += 2.0 * (a * (3.0 * b)) + (1.0 + (a + (b + 2.0))) + ((4.0 * t) * a) * 0.25;
    r.w += -(-t) + abs(-t) + abs(abs(t)) + (0.0 - t) + (t - 0.0) + t * -1.0 + -1.0 * b.w + 0.0 * a.w + t / 1.0;
    r.w += float(a.x + t < 0.0) + float(0.0 >= a.y + t) + float(a.z + b.z == 0.0) + float(a.xy + 1.0 == vec2(0.0));
    color = sum + vec4(whole);
    other = r + vec4(~~whole.x, whole.y << 0, whole.z >> 0, 0 << whole.w);
}
