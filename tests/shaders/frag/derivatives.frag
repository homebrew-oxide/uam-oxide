#version 460
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
void main() {
    o = dFdx(c) + dFdy(c) * fwidth(c);
    o.xy += dFdxFine(c.xy) + dFdyFine(c.zw) + fwidthFine(c.x);
    o.zw += dFdxCoarse(c.xy) + dFdyCoarse(c.zw) + fwidthCoarse(c.w);
}
