#version 460
layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 o;
float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
float value(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
void main() {
    float sum = 0.0, amplitude = 0.5;
    vec2 p = uv * 8.0;
    for (int i = 0; i < 5; i++) { sum += amplitude * value(p); p = mat2(0.8, 0.6, -0.6, 0.8) * p * 2.03; amplitude *= 0.5; }
    o = mix(vec4(0.1, 0.2, 0.4, 1.0), vec4(1.0, 0.9, 0.7, 1.0), smoothstep(0.2, 0.8, sum));
}
