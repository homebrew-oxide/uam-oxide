#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in ivec2 i;
struct Item { vec4 v[3]; float f; };
void store(out vec4 x, inout float y, inout int n) { x = vec4(y); y += 1.0; n++; }
void swap(inout Item x, inout Item y) { Item t = x; x = y; y = t; }
void component(out float x, inout vec2 y) { x = y.x; y = y.yx; }
void columns(inout mat3 m, inout vec3 c) { c = m[1]; m = m * 2.0; }
void main() {
    vec4 values[4]; Item items[3]; mat3 m = mat3(a.x); int n = i.x; ivec4 k = ivec4(i, i);
    for (int j = 0; j < 4; j++) values[j] = a * float(j);
    for (int j = 0; j < 3; j++) { items[j].f = float(j); for (int l = 0; l < 3; l++) items[j].v[l] = a.wzyx; }
    store(values[n], items[n].f, n);
    store(items[n++].v[i.y], values[i.y].x, k[i.x]);
    swap(items[i.x], items[i.y]);
    component(values[i.x][i.y], values[i.y].zw);
    component(m[1].y, values[0].yx);
    columns(m, m[i.x]);
    gl_Position = values[i.x] + items[i.y].v[i.x] + vec4(items[0].f, m[0]) + vec4(k);
}
