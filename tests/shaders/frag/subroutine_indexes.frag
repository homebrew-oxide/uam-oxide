#version 460
layout(location = 0) in vec4 v;
layout(location = 1) flat in ivec2 index;
layout(location = 0) out vec4 color;
subroutine float kind(float x);
subroutine(kind) layout(index = 0) float twice(float x) { return x * 2.0; }
subroutine(kind) layout(index = 1) float half_of(float x) { return x * 0.5; }
layout(location = 0) subroutine uniform kind single;
layout(location = 1) subroutine uniform kind list[2];
layout(location = 3) subroutine uniform kind table[2][3];
void main() {
    float x = single(v.x) + list[0](v.y) + list[index.x](v.z);
    x += table[1][2](v.x) + table[index.x][index.y](v.y) + table[index.y & 1][0](v.w);
    color = vec4(x);
}
