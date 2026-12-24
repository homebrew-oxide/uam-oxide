#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
invariant gl_Position;
layout(location = 0) invariant out vec4 v;
layout(location = 1, component = 0) out vec2 x;
layout(location = 1, component = 2) out vec2 y;
layout(location = 2) precise out vec4 p;
struct S { vec4 a; float b[2]; };
layout(location = 3) out S s;
layout(location = 8) out Block { vec4 c; vec3 d[2]; } block;
void main() {
    gl_Position = a * b + b;
    v = a * b + b.yxwz;
    x = a.xy; y = b.zw;
    p = a * b + a;
    precise float q = a.x * b.x + b.y;
    p.w = q;
    s.a = a; s.b[int(b.x)] = 2.0;
    block.c = b; block.d[int(b.y)] = a.xyz; block.d[1].z = 3.0;
}
