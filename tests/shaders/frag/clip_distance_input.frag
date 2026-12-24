#version 460
in float gl_ClipDistance[6];
in float gl_CullDistance[2];
layout(location = 0) flat in int number;
layout(location = 0) out vec4 color;
float total(float d[6]) { float sum = 0.0; for (int i = 0; i < 6; i++) sum += d[i]; return sum; }
void main() {
    float copy[2] = gl_CullDistance;
    color = vec4(gl_ClipDistance[0], gl_ClipDistance[number], total(gl_ClipDistance), copy[number]);
}
