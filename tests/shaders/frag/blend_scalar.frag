#version 320 es
precision highp float;
layout(location = 0) in float a;
layout(location = 0) out float color;
layout(blend_support_colorburn) out;
layout(blend_support_softlight) out;
layout(blend_support_hsl_luminosity) out;

void main() {
    if (a < 0.0)
        discard;
    color = a;
}
