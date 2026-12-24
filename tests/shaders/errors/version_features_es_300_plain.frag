#version 300 es
precision mediump float;
in vec4 v;
flat in struct Array { float a[2]; } array_inside;
flat in struct Outer { Array b; } struct_inside;
flat in Array array_of_struct[2];
layout(location = 0) out vec4 color;
layout(location = 0) uniform vec4 located;
uniform sampler2D textures[2];
uniform int a;
float sin(float x) { return x; }
float initialized = v.x;
void main() {
    float d = 1;
    d = float(a) + a;
    d = texture(textures[a], v.xy).x;
    color = v;
}
