#version 460
#extension GL_NV_viewport_array2 : require
layout(viewport_relative) out highp int gl_Layer;
layout(location = 0) in vec3 position;
layout(location = 1) in int mask;
void main() {
    gl_Position = vec4(position, 1.0);
    gl_ViewportMask[0] = mask;
    gl_Layer = 2;
}
