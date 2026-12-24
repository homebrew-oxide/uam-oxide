#version 460
#extension GL_ARB_shader_viewport_layer_array : require
layout(location = 0) in vec3 position;
void main() {
    gl_Position = vec4(position, 1.0);
    gl_Layer = gl_InstanceID % 4;
    gl_ViewportIndex = gl_InstanceID / 4;
}
