#version 320 es
precision highp float;
precision highp int;
precision mediump sampler2DArray;
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
layout(binding = 1) uniform mediump sampler2DArray s;
layout(std140, binding = 0) uniform U { lowp vec4 k; } u;
void main() { o = texture(s, c.xyz) * u.k; o.x = float(findMSB(int(c.y))); }
