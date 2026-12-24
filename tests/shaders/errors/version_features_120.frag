#version 120
uniform int a;
varying int integer;
varying vec4 v;
struct Pair { float a; };
varying Pair pair;
const float c = sin(1.0);
void main() {
    gl_FragColor = v;
}
