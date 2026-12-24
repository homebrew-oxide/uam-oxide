#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
layout(std140, binding = 0, row_major) uniform U { mat4 a; mat3 b; mat2x3 d; layout(column_major) mat4x2 e; mat2 f; };
void main() {
    mat4 x = transpose(a) * inverse(a);
    mat3 y = b * matrixCompMult(b, mat3(x)) + outerProduct(c.xyz, c.yzw);
    mat2 z = f * inverse(f) - mat2(determinant(y), determinant(a), 1.0, determinant(f));
    y /= 2.0; y[0] *= y; x += 1.0; x = -x; ++x[2];
    o = x * c + c * x + vec4(y * c.xyz, 1.0) + vec4(z * c.xy, (d * c.xy).yz) + vec4(e * c, d[1].xy);
    o.xyz += inverse(y)[1];
    if (a == x || b != y) o = -o;
}
