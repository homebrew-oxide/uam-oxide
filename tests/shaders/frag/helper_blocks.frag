#version 460
layout(std140, binding = 1) uniform A { vec4 one; vec4 two[3]; } a;
layout(std430, binding = 2) buffer B { vec4 one; int list[]; } b[2];
layout(shared, binding = 4) uniform C { vec3 value; float tail; };
layout(packed, binding = 5) uniform D { mat3 basis; };
layout(std430, binding = 6) restrict writeonly buffer E { layout(offset = 16) vec2 out_pair; layout(align = 32) float aligned; };
layout(location = 0) flat in int n;
layout(location = 0) out vec4 o;
void main() {
    o = a.two[n] + b[0].one + b[1].list[n] + vec4(value * basis, tail);
    b[1].list[n + 1] = b[0].list.length();
    out_pair = o.xy; aligned = o.z;
}
