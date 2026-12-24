#version 300 es
in vec4 no_precision;
precision mediump float;
uniform sampler3D no_sampler_precision;
in mediump vec4 v;
in mediump float arrays[2];
in struct Inside { float a[2]; } inside;
flat in struct InsideStruct { Inside b; } inside2;
layout(location = 0) out vec4 color;
layout(location = 1) out vec4 colors[2];
layout(location = 0) uniform vec4 located;
uniform sampler2D textures[2];
uniform int a;
float sin(float x) { return x; }
float unsized[];
float unsized2[] = float[](1.0, 2.0);
float initialized = v.x;
void main() {
    float d = 1;
    d = float(a) + a;
    d = texture(textures[a], v.xy).x;
    double e = 1.0;
    colors[a] = v;
    color = v;
}
