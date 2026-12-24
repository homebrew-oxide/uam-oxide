#version 460
#extension GL_ARB_shader_stencil_export : enable
#extension GL_ARB_fragment_layer_viewport : enable
layout(location = 0) in vec4 a;
layout(location = 0) out vec4 color[4];
layout(depth_greater) out float gl_FragDepth;
void main() {
    gl_FragDepth = a.x;
    if (a.y > 0.5) { gl_FragDepth = a.z; color[1].x = 2.0; }
    gl_SampleMask[0] = gl_SampleMaskIn[0] & 5;
    if (a.z > 0.5) gl_SampleMask[0] = 3;
    color[0] = a;
    if (a.w > 0.25) color[0].yz = vec2(1.0);
    color[int(a.x) & 3].z = float(gl_Layer + gl_ViewportIndex) + gl_SamplePosition.x + gl_PointCoord.y;
    if (gl_HelperInvocation || !gl_FrontFacing) color[2] = vec4(gl_PrimitiveID);
    if (a.x > 0.125) discard;
}
