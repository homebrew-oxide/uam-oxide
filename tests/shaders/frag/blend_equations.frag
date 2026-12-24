#version 320 es
precision highp float;
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color;
layout(blend_support_all_equations) out;

void main() {
    color = a;
    if (a.x > 0.5)
        return;
    for (int i = 0; i < int(a.y); i++) {
        color.z += 0.25;
        if (color.z > a.w)
            return;
    }
    color.y = a.z;
}
