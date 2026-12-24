#version 460
layout(location = 0) in vec4 v;
layout(location = 1) flat in ivec2 index;
layout(location = 0) out vec4 color;
struct Pair { vec2 a[3]; mat2 b; };
void set(out float x, inout vec2 y) { x = 2.0; y += x; }
void set_double(out double x) { x = 1.0lf; }
void set_column(out vec2 x) { x = vec2(3.0); }
int next(inout int i) { return i++; }
void main() {
    float list[4] = float[4](1.0, 2.0, 3.0, 4.0);
    Pair pairs[2];
    pairs[0] = Pair(vec2[3](v.xy, v.zw, v.xw), mat2(v));
    pairs[1] = pairs[0];
    int i = index.x;
    set(list[i++], pairs[i].a[index.y]);
    set(pairs[next(i)].b[index.y][index.x], pairs[index.x].a[next(i)].yx);
    set(list[index.x + index.y], pairs[i].b[i]);
    set_column(pairs[index.y].b[i++]);
    double d;
    set_double(d);
    vec4 w = v;
    set(w[i], w.zy);
    color = w + vec4(list[1], pairs[1].a[2], float(d)) + vec4(pairs[i].b);
}
