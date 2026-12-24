#version 120
attribute vec4 position;
attribute vec4 weight;
varying vec3 normal;
varying vec4 coord[2];
void main() {
    gl_Position = position;
    gl_ClipVertex = position * 2.0;
    coord[int(weight.x)] = weight;
    gl_FogFragCoord = weight.x;
    gl_FrontColor = weight;
    gl_BackColor = weight.yzwx;
    gl_FrontSecondaryColor = weight.wwww;
    gl_PointSize = 3.0;
    normal = gl_Normal * gl_MultiTexCoord0.xyz + gl_Color.xyz;
}
