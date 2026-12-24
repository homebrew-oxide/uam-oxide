#version 460
layout(location = 0) out vec4 color;
layout(location = 0) in vec4 v;
#pragma warning(on)
#pragma optimize(on)
#pragma debug(on)
void main() {
    float a = (v.x, v.y); float b, c = (b = v.z, b * 2.0);
    int i = 0, j = 0;
    for (i = 0, j = 5; i < j; i++, j--) a += float(i * j);
    vec2 e[2] = { { v.x, 1.0 }, { 2.0, v.y } };
    mat2 m = { { v.x, 1.0 }, { 2.0, v.y } };
    struct Item { float a; ivec2 b; } item = { v.x, { 1, 2 } };
    color = vec4(a + b, c, e[1] * m) + item.a + vec4(item.b, 0, 0);
}
