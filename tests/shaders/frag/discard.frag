#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
layout(binding = 0) uniform sampler2D s;
float test(float x) { if (x < 0.1) discard; return x * 2.0; }
void main() {
    vec4 t = texture(s, c.xy);
    if (t.a < 0.5) discard;
    for (int i = 0; i < 8; i++) { if (c.z > float(i)) { if (c.w > 3.0) discard; t *= 1.5; } }
    o = t * test(c.w);
}
