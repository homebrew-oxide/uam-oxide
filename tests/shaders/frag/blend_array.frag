#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 colors[2];
layout(blend_support_overlay) out;

void main() {
    colors[0] = a;
    colors[1] = a.wzyx;
}
