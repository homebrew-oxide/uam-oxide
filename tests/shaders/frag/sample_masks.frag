#version 460
layout(location = 0) in vec4 v;
layout(location = 0) out vec4 color;
void main() {
    color = v * float(bitCount(gl_SampleMaskIn[0])) + float(gl_HelperInvocation);
    gl_SampleMask[0] = gl_SampleMaskIn[0] & 5;
}
