#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 0) out vec4 o;
void main() {
    o = radians(a) + degrees(b) + sin(a) * cos(b) - tan(a) + asin(a) + acos(b) + atan(a, b) + atan(a) + sinh(a) + cosh(b) + tanh(a) + asinh(a) + acosh(b) + atanh(a);
    o += pow(a, b) + exp(a) + log(b) + exp2(a) + log2(b) + sqrt(abs(a)) + inversesqrt(b);
    o += abs(a) + sign(b) + floor(a) + trunc(b) + round(a) + roundEven(b) + ceil(a) + fract(b) + mod(a, 3.0) + mod(a, b) + min(a, b) + max(a, 0.5) + clamp(a, b, vec4(1)) + mix(a, b, 0.3) + mix(a, b, greaterThan(a, b)) + step(a, b) + step(0.5, b) + smoothstep(a, b, a.wzyx) + fma(a, b, o);
    vec4 whole; o += modf(a, whole) + whole;
    o.xyz += cross(a.xyz, b.xyz) + normalize(a.xyz) + reflect(a.xyz, b.xyz) + refract(a.xyz, b.xyz, 1.5) + faceforward(a.xyz, b.xyz, o.xyz);
    o.w += length(a) + distance(a.xy, b.xy) + dot(a, b) + length(a.x);
    if (isnan(a.x) || isinf(b.y) || all(equal(a, b)) || any(notEqual(a, b)) || any(not(greaterThan(a, b)))) o = min(max(o, 0.0), 1.0);
}
