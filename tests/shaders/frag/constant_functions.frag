#version 460
layout(location = 0) in float x;
layout(location = 0) out vec4 color;
layout(location = 1) out uvec4 bits;
layout(location = 2) out ivec4 numbers;
const uint packed_half = packHalf2x16(vec2(1.5, -0.1));
const uint packed_snorm = packSnorm2x16(vec2(0.3, -1.5));
const uint packed_unorm = packUnorm2x16(vec2(0.3, 1.5));
const uint packed_snorm4 = packSnorm4x8(vec4(0.3, -0.3, 2.0, -2.0));
const uint packed_unorm4 = packUnorm4x8(vec4(0.3, -0.3, 2.0, 0.5));
const vec2 half_values = unpackHalf2x16(0x3c017bffu);
const vec2 snorm = unpackSnorm2x16(0x80017fffu);
const vec2 unorm = unpackUnorm2x16(0x80017fffu);
const vec4 snorm4 = unpackSnorm4x8(0x80017fffu);
const vec4 unorm4 = unpackUnorm4x8(0x80017fffu);
const double joined = packDouble2x32(uvec2(1u, 0x3ff00000u));
const uvec2 split = unpackDouble2x32(1.75lf);
void main() {
    color = vec4(half_values, snorm) + vec4(unorm, 0.0, 0.0) + snorm4 * unorm4 * x;
    color.x += ldexp(1.5, -140) + ldexp(1.5, 3) + dot(vec3(1.0, 2.0, 3.0), vec3(0.5));
    color.y += float(joined) + float(ldexp(1.5lf, 4)) + float(dot(dvec2(1.0lf), dvec2(2.0lf)));
    color.z += uintBitsToFloat(0x3f800000u) + intBitsToFloat(0x40000000);
    color.w += determinant(mat3(2.0)) + length(vec2(3.0, 4.0)) + inverse(mat2(2.0))[1].y;
    bits = uvec4(packed_half, packed_snorm, packed_unorm, packed_snorm4 ^ packed_unorm4);
    bits.x += bitfieldExtract(0xf0f0u, 4, 8) + bitfieldInsert(0u, 0xffu, 4, 8) + bitfieldReverse(5u);
    bits.yz += split;
    bits.w += floatBitsToUint(1.0) + uint(findMSB(0x100u)) + uint(bitCount(0xffu));
    numbers = ivec4(findMSB(-1), findMSB(-256), findLSB(0), findLSB(8));
    numbers.x += bitfieldExtract(-16, 2, 5) + bitfieldReverse(1) + floatBitsToInt(-1.0);
    numbers.y += bitfieldInsert(-1, 0, 3, 7);
}
