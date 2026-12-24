#version 460
layout(quads) in;
float sum(float v[4]) { return v[0] + v[1] + v[2] + v[3]; }
void main() {
    float copy[2] = gl_TessLevelInner;
    gl_Position = vec4(sum(gl_TessLevelOuter), copy[1], gl_TessLevelOuter[int(gl_TessCoord.x)], 1.0);
}
