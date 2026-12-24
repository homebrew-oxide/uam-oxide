#version 120
attribute vec4 position;
attribute mat3 frame;
varying vec4 v_a[3];
varying mat3 v_m;
varying float v_f;
void main() {
    gl_Position = position;
    gl_FrontColor = gl_Color;
    gl_BackColor = position;
    gl_FogFragCoord = 1.0;
    v_a[1] = position;
    v_m = frame;
    v_f = 1.0;
}
