#version 460
layout(location = 0) in vec4 position;
layout(location = 1) in int number;
layout(location = 0) out float sum;
out gl_PerVertex { vec4 gl_Position; float gl_ClipDistance[5]; float gl_CullDistance[2]; };

void fill(out float d[5], float x) {
    for (int i = 0; i < 5; i++)
        d[i] = x * float(i);
}
void change(inout float d[5]) { d[2] += 1.0; }
float total(float d[2]) { return d[0] + d[1]; }

void main() {
    gl_Position = position;
    fill(gl_ClipDistance, position.x);
    change(gl_ClipDistance);
    gl_CullDistance = float[2](position.y, position.z);
    gl_CullDistance[number & 1] = position.w;
    if (gl_ClipDistance[number] > 0.5)
        gl_ClipDistance[number] = gl_CullDistance[0];
    float copy[5] = gl_ClipDistance;
    sum = total(gl_CullDistance) + copy[number] + gl_ClipDistance[uint(number)];
}
