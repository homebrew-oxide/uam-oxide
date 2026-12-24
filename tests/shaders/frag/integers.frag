#version 460
layout(location = 0) flat in ivec4 a;
layout(location = 1) flat in uvec4 b;
layout(location = 0) out ivec4 x;
layout(location = 1) out uvec4 y;
void main() {
    x = a / 3 + a % 7 - (a << 2) + (a >> b.x) * ~a;
    y = b / 10u + b % 16u ^ (b & 0xffu) | (b >> 3) + b * 5u;
    x += a / a.wzyx + a % a.x; y += b / b.y + b % b.wzyx;
    x += bitfieldExtract(a, 3, 5) + bitfieldInsert(a, x, 4, 8) + bitfieldReverse(a) + bitCount(a) + findLSB(a) + findMSB(a) + abs(a) + sign(a) + min(a, 5) + max(a, x) + clamp(a, -3, 9);
    y += bitfieldExtract(b, 1, 6) + bitfieldInsert(b, y, 2, 3) + bitfieldReverse(b) + uvec4(bitCount(b) + findLSB(b) + findMSB(b)) + min(b, y) + max(b, 7u);
    uint carry, borrow, hi, lo; int ihi, ilo;
    y.x += uaddCarry(b.x, b.y, carry) + carry; y.y += usubBorrow(b.x, b.y, borrow) + borrow;
    umulExtended(b.x, b.y, hi, lo); imulExtended(a.x, a.y, ihi, ilo);
    y.zw += uvec2(hi, lo); x.zw += ivec2(ihi, ilo);
    x -= mix(a, x, lessThan(a, x)); y = uvec4(greaterThanEqual(b, y)) + y;
}
