#version 100
uniform int a;
varying float no_precision;
precision mediump float;
varying vec4 v;
varying int integer;
float array[2] = float[2](1.0, 2.0);
float unsized[];
uniform sampler2D textures[2];
float sin(float x) { return x; }
const float c = 1;
void main() {
    int b = a & 1;
    b = a % 2;
    float d = 1;
    float e = float(a) + a;
    for (int i = 0; i < a; i++) { d += texture2D(textures[i], v.xy).x; }
    while (d < 1.0) { d += 1.0; }
    vec4 f[2]; vec4 g[2];
    f = g;
    bool h = f == g;
    gl_FragColor = v[a] * d;
    gl_FragData[a] = v;
}
