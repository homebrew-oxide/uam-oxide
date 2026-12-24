#version 460
#extension GL_ARB_shader_stencil_export : require
layout(location = 0) in vec4 c;
layout(location = 0) out vec4 o;
void main() { o = c; gl_FragStencilRefARB = int(c.x * 255.0); gl_FragDepth = c.y; }
