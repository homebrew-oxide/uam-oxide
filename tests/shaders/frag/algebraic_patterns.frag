#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) in vec4 c;
layout(binding = 0) uniform sampler2D s;
layout(binding = 0) uniform M { mat4 m; mat4 n; layout(row_major) mat4 o; };
void main() {
    vec4 r = vec4(a.x * a.x + a.y * a.y, a.x * b.x + a.y * b.y, a.x * b.x + a.y * b.y + a.z * b.z, a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w);
    r += a * (1.0 - c) + b * c + a * (1.0 - c.x) + b * c.x + (c * (b - a) + a) + texture(s, a.xy) * b + texture(s, a.xy) * c;
    r += transpose(m) * a + a * transpose(n) + o * b + b * o + transpose(m * n) * c + (m + n) * b + m[0] * n[1];
    r += vec4(!(a.x == b.x), !(a.x < b.x) && !(a.y >= b.y), a.x + 0.0 == b.x, a.x - b.x < 0.0) + vec4(-a.x > 0.0, abs(a.x) == 0.0, -a.x == -b.x, 0.5 - a.x > 0.0);
    r += float(a.x > 0.0 && true || false) + float(a.y > 0.0 ^^ true) + (a.x > 0.0 ? 1.0 : 0.0) * b + (a.y > 0.0 ? b : vec4(0.0)) + min(max(a, 0.0), 0.5) + max(min(b, 1.0), 0.5);
    r += pow(a, vec4(0.5)) + pow(vec4(2.0), b) + pow(a, vec4(4.0)) + pow(vec4(1.0), b) + log2(exp2(c)) + exp(log(c)) + sqrt(a) * sqrt(b) + vec4(dot(a, vec4(1.0, 0.0, 0.0, 0.0)), dot(b, vec4(0.0, 1.0, 1.0, 0.0)), dot(c, vec4(0.0)), dot(a, a));
    color = r / 2.0 + (a + 1.0) - 1.0 + fract(a) - floor(b) + (a / b) * b + 0.0 / c + 1.0 / (1.0 / c) + (a * 2.0 + b * 2.0) + clamp(a + b, 0.0, 1.0);
}
