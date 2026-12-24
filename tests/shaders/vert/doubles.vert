#version 460
layout(location = 0) in dvec3 position;
layout(location = 2) in double scale;
layout(location = 3) in dvec4 wide;
layout(location = 5) in vec4 plain;
layout(location = 0) flat out dvec2 out_pair;
layout(std140, binding = 2) uniform Block { dmat4 matrix; dvec3 offset; double bias; };
void main() {
    dvec4 p = matrix * dvec4(position * scale + offset, 1.0LF);
    p = mix(p, wide, bias);
    out_pair = fma(p.xy, p.zw, dvec2(bias)) - floor(p.xz);
    gl_Position = vec4(p) + plain;
}
