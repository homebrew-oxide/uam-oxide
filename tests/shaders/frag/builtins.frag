#version 460
layout(location = 0) out vec4 o;
in vec4 gl_FragCoord;
in float gl_ClipDistance[4];
in float gl_CullDistance[2];
void main() {
    o = gl_FragCoord * (gl_FrontFacing ? 1.0 : -1.0);
    o.xy += gl_PointCoord + gl_SamplePosition;
    o.z += float(gl_SampleID + gl_PrimitiveID + gl_Layer * gl_ViewportIndex + gl_NumSamples);
    o.w += gl_ClipDistance[1] + gl_CullDistance[1] + (gl_HelperInvocation ? 0.5 : 0.25);
    gl_SampleMask[0] = gl_SampleMaskIn[0] & 0x5;
    gl_FragDepth = gl_FragCoord.z * 0.5;
}
