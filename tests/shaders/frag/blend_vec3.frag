#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(location = 0) out vec3 color;
layout(blend_support_screen) out;
layout(blend_support_hsl_hue) out;

void main() {
    color = a.xyz;
}
