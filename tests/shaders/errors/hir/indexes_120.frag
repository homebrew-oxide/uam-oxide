//: 0:9(27): warning: sampler arrays indexed with non-constant expressions will be forbidden in GLSL 1.30 and later
//: 0:10(19): error: unsized array index must be constant
//: 0:11(19): error: error index must be >= 0
#version 120
uniform sampler2D samplers[3];
uniform int i;
uniform float unknown[];
void main() {
    gl_FragColor = texture2D(samplers[i], vec2(0.0));
    gl_FragColor.x = unknown[i];
    gl_FragColor.y = unknown[-1];
}
