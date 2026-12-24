#version 460
#extension GL_ARB_shader_stencil_export : require
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color;
void main() {
    int s = int(a.x);
    gl_FragStencilRefARB = s;
    if (a.y > 0.5) gl_FragStencilRefARB = s * 3;
    gl_FragDepth = a.z;
    if (a.w > 0.5) gl_FragDepth = a.y;
    color = a;
}
