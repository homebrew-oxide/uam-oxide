#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) flat in ivec4 n;
layout(location = 0) out vec4 color;
layout(location = 1) out vec4 other;
void swap(inout vec4 x, inout vec4 y) { vec4 t = x; x = y; y = t; }
void rotate(inout float x, inout float y, inout float z) { float t = x; x = y; y = z; z = t; }
void main() {
    vec4 x = a, y = b, z;
    z = x; z = y; z = x; x = y;
    if (n.x > 0) { z = y; y = x; x = z; }
    swap(x, y); swap(y, z); swap(z, x);
    rotate(x.x, y.y, z.z); rotate(x.x, x.y, x.z);
    for (int i = 0; i < n.y; i++) { swap(x, y); x.w = z.w; z.w = y.w; z = z; if (x.x > 3.0) { y = x; } }
    x.xy = x.yx; x.xyzw = x.xyzw; y = y.xyzw; z.zw = z.xy;
    vec4 unused = x * y; unused.x = 1.0; unused.yz = b.xx; unused = a;
    vec4 parts; parts.x = a.x; parts.y = a.y; parts.xy = b.zw; parts.zw = a.xy; parts.w = b.x; parts.y = 2.0;
    float list[3]; list[0] = x.x; list[1] = 1.0; list[2] = 2.0; list[1] = x.y; list[n.z] = 3.0;
    if (n.w > 2) { color = x; other = y; if (a.x < 0.0) { color = z; discard; } }
    else { color = y; other = parts; }
    color += unused + list[1] + list[n.w];
    other += z;
}
