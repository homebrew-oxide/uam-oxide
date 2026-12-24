#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in vec4 b;
layout(location = 2) flat in ivec4 k;
layout(location = 0) out vec4 color;
layout(location = 1) out ivec4 integers;
layout(std140, binding = 8) uniform Input { int stop; };
void main() {
    vec4 same = a, inverse = a, other = b;
    int off = 1;
    // Hides from the first optimizer that the values are the same.
    while (true) {
        same = a; inverse = 1.0 / a; other = sqrt(b); off = 0;
        if (stop < 1) break;
    }
    // Minimum and maximum of equal values, also with a modifier.
    color = max(same, a) + min(-same, -a) * max(abs(same), abs(a));
    color.x += max(-same.x, -a.x);
    // Reciprocals of reciprocals and roots.
    color += 1.0 / inverse + 1.0 / other + 1.0 / -inverse;
    // Selections with a constant condition.
    color.y += off != 0 ? a.y : b.y;
    color.z += off == 0 ? a.z : b.z;
    integers.x = off != 0 ? k.x : k.y;
    // Comparisons joined in all ways.
    bool less = a.x < b.x, equal = a.y == b.y, more = k.x > k.y;
    integers.y = int(less && equal) + int(less || more) * 2 + int(less != more) * 4 + int(!less && !more) * 8;
    integers.y += int(less && equal && more) * 16;
    // The negated flag and its use as a number.
    integers.z = -int(less) + -int(more) + int(-float(equal));
    color.w += float(!less) + float(!more) - float(equal) + (less ? 0.0 : 1.0);
    // Rounding in a conversion.
    integers.w = int(ceil(a.x)) + int(floor(a.y)) + int(trunc(a.z)) + int(roundEven(a.w)) + int(uint(ceil(b.x)));
    // Parts of a register.
    color += vec4(k.x & 0xff, (k.x >> 8) & 0xff, k.x >> 24, uint(k.x) >> 24);
    color += vec4(k.y & 0xffff, k.y >> 16, bitfieldExtract(k.y, 8, 8), (k.y << 8) >> 24);
    color += vec4(bitfieldExtract(k.z, 16, 16), (k.z << 16) >> 16, ((k.z << 8) >> 16) & 0xff, (k.z >> 4) & 0xff);
    // Modifiers.
    color += abs(-abs(a)) + -(-b) + -abs(b) + clamp(-abs(a) * b, 0.0, 1.0);
}
