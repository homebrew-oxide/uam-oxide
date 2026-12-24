#version 460
layout(location = 0) in vec4 c;
layout(location = 1) flat in uvec4 b;
layout(location = 0) out vec4 o;
layout(location = 1) out uvec4 p;
void main() {
    p = uvec4(packUnorm2x16(c.xy), packSnorm2x16(c.zw), packUnorm4x8(c), packSnorm4x8(c));
    p.x ^= packHalf2x16(c.xz); p.yz += unpackDouble2x32(packDouble2x32(b.xy));
    o = unpackUnorm4x8(b.x) + unpackSnorm4x8(b.y) + vec4(unpackUnorm2x16(b.z), unpackSnorm2x16(b.w)) + unpackHalf2x16(b.x).xyxy;
    o += intBitsToFloat(floatBitsToInt(c) + 1) + uintBitsToFloat(floatBitsToUint(c) & 0x7fffffffu);
    ivec4 e; vec4 m = frexp(c, e); o += ldexp(m, e + 1);
}
