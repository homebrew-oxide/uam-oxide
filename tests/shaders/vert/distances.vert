#version 460
layout(location = 0) in vec4 a;
layout(location = 1) in int i;
out float gl_ClipDistance[4];
out float gl_CullDistance[3];
float sum(float x[4]) { return x[0] + x[1] + x[2] + x[3]; }
void fill(out float x[3]) { x = float[3](a.x, a.y, a.z); }
void main() {
    float values[4] = float[4](a.x, a.y, a.z, a.w);
    gl_ClipDistance = values;
    gl_ClipDistance[i] = 2.0;
    fill(gl_CullDistance);
    gl_Position = a * sum(gl_ClipDistance);
    values = gl_ClipDistance;
    gl_PointSize = values[i];
}
