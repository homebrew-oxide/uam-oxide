#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
void main() {
    float a = 1.5e3 + .25 + 1. + 1e-10f + 3.4028235e38 + 0.1F; int b = 0x7fffffff + 017 + 2147483647; uint d = 4294967295u + 0xABCDEFu;
    double e = 1.0lf + 2.5LF; bool f = true; const vec3 k = vec3(1, 2, 3) * 2.0;
    o = c * a + float(b) + float(d) + float(e) + (f ? k.xyzz : k.zyxx) + vec4(-0.0, 1.0 / 3.0, sqrt(2.0), sin(1.0));
}
