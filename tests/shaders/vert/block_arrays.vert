#version 460
layout(binding = 0, std140) uniform Block { vec4 a; vec4 b[8]; } blocks[3];
layout(binding = 0, std430) buffer Storage { ivec4 c; ivec4 d[]; } storage[2];
layout(location = 0) in ivec4 n;
layout(location = 0) out vec4 v;
void main() {
    v = blocks[n.x].b[n.y] + blocks[n.x].a + blocks[1].b[n.y + 2] + blocks[n.x].b[3];
    v += vec4(storage[n.x].d[n.y]) + vec4(storage[1].d[n.z - 1]) + vec4(storage[n.x].c) + float(storage[n.x].d.length());
    storage[n.x].d[n.w] = n;
    v.x += float(atomicAdd(storage[n.x].d[n.y].x, 3)) + float(atomicCompSwap(storage[n.x].c.y, 1, n.z));
    gl_Position = v;
}
