#version 120
varying vec4 v_a[3];
varying mat3 v_m;
varying float v_f;
void main() {
    gl_FragColor = gl_Color + gl_FogFragCoord + v_a[2] + v_m[1].xyzz + v_f + gl_SecondaryColor;
}
